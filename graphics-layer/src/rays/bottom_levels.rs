//! A bottom level built or updated: its triangles made in the pool from the game's geometry,
//! the build or refit from them, and the compacted size where the game asked for it.

use super::base::{Base, ListOfTheGame, Moment, UseOnTheGpu};
use super::builder::{Rays, UPDATES_OF_NOTHING_KEPT, UpdateOfNothing};
use super::builder_formats::{Build, Geometry, Inputs, geometries};
use super::memory::{GameMemory, GameRange};
use super::piece_of_work::PieceOfWork;
use super::pool::PoolRange;
use super::refusal::Refusal;
use super::sizes::usage_of;
use super::structures::{BottomLevel, Structure};
use super::triangle_copy::TriangleCopy;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::list::UploadOffset;
use graphics_layer_metal::ray_structures::{StructureHandle, StructureShape, StructureUsage};
use graphics_layer_metal::ray_triangles::{IndexForm, NO_TRANSFORM, Transform, TriangleSource};
use graphics_layer_metal::ray_words::{RayCommand, Scratch};

const COMPACTED_SIZE_BYTE_COUNT: u64 = 8;

/// The geometries of one bottom level, each with where the GPU reads it from.
struct TriangleSources {
    copy: TriangleCopy,
    /// Indices, positions, and what the kernel is told, in the order of the geometries.
    sources: Vec<(GpuAddress, GpuAddress, TriangleSource)>,
}

fn transform_of(memory: &(impl GameMemory + ?Sized), geometry: &Geometry) -> Result<Transform, Refusal> {
    if geometry.transform == 0 {
        return Ok(NO_TRANSFORM);
    }
    // The game writes a transform where it makes the description, before the call.
    let bytes = memory.bytes_at(geometry.transform, 48).ok_or(Refusal::Unreadable)?;
    Ok(std::array::from_fn(|index| {
        u32::from_le_bytes([bytes[4 * index], bytes[4 * index + 1], bytes[4 * index + 2], bytes[4 * index + 3]])
    }))
}

/// What of a build its triangles do not say.
struct BuiltFromTriangles {
    structure: StructureHandle,
    usage: StructureUsage,
    scratch: Scratch,
    refits: bool,
}

impl Rays {
    /// Where the GPU reads each geometry from. Every range is the base's word that it is
    /// resident for the list; one that is not refuses the bottom level before any command.
    fn triangle_sources(
        &self,
        base: &mut (impl Base + ?Sized),
        memory: &(impl GameMemory + ?Sized),
        list: ListOfTheGame,
        described: &[Geometry],
    ) -> Result<TriangleSources, Refusal> {
        let copy = TriangleCopy::of(described.iter().map(|geometry| (geometry.triangle_count(), geometry.is_opaque)));
        let mut sources = Vec::with_capacity(described.len());
        for geometry in described {
            let triangle_count = geometry.triangle_count();
            if triangle_count == 0 {
                // One triangle at the origin: no vertex is within a count of none, so the
                // kernel reads nothing. The pool stands in for a buffer to bind.
                let nothing = TriangleSource {
                    triangle_count: 1,
                    index_form: IndexForm::None,
                    swaps_first_and_last_corner: false,
                    vertex_count: 0,
                    index_dword_count: 0,
                    position_form: geometry.positions,
                    stride_dword_count: 0,
                    position_dword_count: 0,
                    transform: NO_TRANSFORM,
                };
                sources.push((self.pool.buffer.address, self.pool.buffer.address, nothing));
                continue;
            }
            let vertex_range = geometry.vertex_range();
            let dword_count = |range: GameRange| u32::try_from(range.byte_count / 4).map_err(|_| Refusal::TooMany);
            let positions = base
                .resident(list, vertex_range, UseOnTheGpu::Read)
                .ok_or(Refusal::VerticesNotResident)?;
            let (indices, index_dword_count) = match geometry.index_range(memory)? {
                Some(range) => (
                    base.resident(list, range, UseOnTheGpu::Read).ok_or(Refusal::IndicesNotResident)?,
                    dword_count(range)?,
                ),
                None => (positions, 0),
            };
            let source = TriangleSource {
                triangle_count,
                index_form: geometry.indices,
                swaps_first_and_last_corner: geometry.swaps_first_and_last_corner,
                vertex_count: geometry.vertex_count,
                index_dword_count,
                position_form: geometry.positions,
                stride_dword_count: (geometry.stride / 4) as u32,
                position_dword_count: dword_count(vertex_range)?,
                transform: transform_of(memory, geometry)?,
            };
            sources.push((indices, positions, source));
        }
        Ok(TriangleSources { copy, sources })
    }

    /// What the kernel is told of each geometry, in the list's upload bytes: asked for before
    /// anything is made, so that a list without room refuses the bottom level whole.
    fn uploaded_parameters(
        base: &mut (impl Base + ?Sized),
        list: ListOfTheGame,
        sources: &TriangleSources,
    ) -> Result<Vec<UploadOffset>, Refusal> {
        sources
            .sources
            .iter()
            .map(|(_, _, source)| base.upload(list, &source.to_bytes()).ok_or(Refusal::NoMemory))
            .collect()
    }

    /// The triangles made anew at `triangles`, and `built` from them.
    fn build_from_triangles(
        &self,
        piece: &mut PieceOfWork,
        sources: &TriangleSources,
        parameters: &[UploadOffset],
        triangles: PoolRange,
        built: BuiltFromTriangles,
    ) {
        let copy_at = self.pool.address_of(triangles);
        for (index, ((indices, positions, source), parameters)) in sources.sources.iter().zip(parameters).enumerate() {
            piece.make_triangles(RayCommand::MakeTriangles {
                indices: *indices,
                positions: *positions,
                triangles: copy_at.offset_by(sources.copy.triangles_of_geometry_at(index)),
                parameters: *parameters,
                threadgroup_count: source.threadgroup_count(),
            });
        }
        let geometries = &sources.copy.geometries;
        piece.build(geometries.iter().map(|geometry| RayCommand::GeometryOfTheNextBottomLevel(*geometry)));
        piece.build([RayCommand::BuildBottomLevel {
            structure: built.structure,
            triangles: copy_at.offset_by(sources.copy.triangles_at()),
            geometry_count: geometries.len() as u32,
            usage: built.usage,
            scratch: built.scratch,
            refits: built.refits,
        }]);
    }

    pub(super) fn build_bottom_level(
        &mut self,
        base: &mut (impl Base + ?Sized),
        memory: &(impl GameMemory + ?Sized),
        list: ListOfTheGame,
        piece: &mut PieceOfWork,
        build: &Build,
        inputs: &Inputs,
    ) -> Result<(), Refusal> {
        let described = geometries(memory, inputs)?;
        if described.is_empty() {
            return Err(Refusal::NoGeometry);
        }
        super::scene_written_down::a_bottom_level_is_built(list, build.target, &described);
        let usage = usage_of(inputs.options);
        let sources = self.triangle_sources(base, memory, list, &described)?;
        let shape = StructureShape::Bottom {
            usage,
            triangle_counts: sources.copy.geometries.iter().map(|geometry| geometry.triangle_count).collect(),
        };
        let sizes = self.sizes_of(base, &shape)?;
        let triangle_count: u64 = sources.copy.geometries.iter().map(|geometry| u64::from(geometry.triangle_count)).sum();

        // An update names the structure it starts from and the one it makes; they may be two
        // (a game keeps last frame's while it makes this frame's). The layer's structure is
        // fitted to triangles made anew, so it needs nothing of the source but its shape:
        // a target that stands in that shape is refitted where it is, and a target that does
        // not is built as any other while its source stands in that shape.
        let update_of = inputs
            .options
            .is_update
            .then(|| if build.source == 0 { build.target } else { build.source });
        // Whether a bottom level stands at the address, and then whether in this shape.
        let stands_in_the_shape = |address: u64| {
            let standing = self.structures.bottom_level_at(address)?;
            Some(standing.geometries == sources.copy.geometries && standing.usage == usage)
        };
        let mut builds_the_target_of_an_update = false;
        if let Some(source) = update_of {
            if !inputs.options.may_be_updated {
                return Err(Refusal::UpdateNotAllowed);
            }
            match (stands_in_the_shape(build.target), stands_in_the_shape(source)) {
                (Some(true), _) => {}
                (_, Some(true)) => builds_the_target_of_an_update = true,
                (None, None) => {
                    self.note_an_update_of_nothing(build.target, build.source);
                    return Err(Refusal::NothingToUpdate);
                }
                _ => return Err(Refusal::UpdateOfAnotherShape),
            }
        }
        let updated = self
            .structures
            .bottom_level_at(build.target)
            .filter(|_| update_of.is_some() && !builds_the_target_of_an_update);
        if let Some(standing) = updated {
            let (structure, triangles) = (standing.structure.handle, standing.triangles);
            let scratch = piece.scratch(base, list, self.whole_scratch(), sizes.refit_scratch_byte_count)?;
            let parameters = Self::uploaded_parameters(base, list, &sources)?;
            let built = BuiltFromTriangles {
                structure,
                usage,
                scratch,
                refits: true,
            };
            self.build_from_triangles(piece, &sources, &parameters, triangles, built);
            self.structures.is_refitted(build.target);
            self.counts.bottom_levels_refitted += 1;
            return Ok(());
        }

        let scratch = piece.scratch(base, list, self.whole_scratch(), sizes.build_scratch_byte_count)?;
        let parameters = Self::uploaded_parameters(base, list, &sources)?;
        let no_commit = Moment::BEFORE_ALL_LISTS;
        let triangles = self.pool.take(base, sources.copy.byte_count()).ok_or(Refusal::PoolFull)?;
        let wants_compacted_size = inputs.options.may_be_compacted && !build.compacted_size_wanted_at.is_empty();
        // Never refitted and not asked for by the game: the layer compacts it by itself (`compacted_unasked`).
        let unasked = !wants_compacted_size
            && super::compacted_unasked::is_on()
            && update_of.is_none()
            && usage.bits() & StructureUsage::REFIT.bits() == 0;
        let compacted_size = if wants_compacted_size || unasked {
            self.pool.take(base, COMPACTED_SIZE_BYTE_COUNT)
        } else {
            None
        };
        let Some(structure) = base.make_structure(sizes.structure_byte_count) else {
            // Nothing names these ranges: they are free again at once.
            self.pool.ranges.give_back_after(triangles, no_commit);
            if let Some(slot) = compacted_size {
                self.pool.ranges.give_back_after(slot, no_commit);
            }
            return Err(Refusal::NoMemory);
        };
        // Fresh ranges, which no list names yet: the CPU may write them.
        self.pool.buffer.write(u64::from(triangles.offset), &sources.copy.leading_bytes());
        if let Some(slot) = compacted_size {
            self.pool
                .buffer
                .write(u64::from(slot.offset), &[0; COMPACTED_SIZE_BYTE_COUNT as usize]);
            piece.write_the_compacted_size(structure.handle, self.pool.address_of(slot));
        }
        if wants_compacted_size {
            for wanted_at in &build.compacted_size_wanted_at {
                let range = GameRange {
                    address: *wanted_at,
                    byte_count: COMPACTED_SIZE_BYTE_COUNT,
                };
                if let Some(at) = base.resident(list, range, UseOnTheGpu::Written) {
                    piece.write_the_compacted_size(structure.handle, at);
                }
            }
        }
        let built = BuiltFromTriangles {
            structure: structure.handle,
            usage,
            scratch,
            refits: false,
        };
        self.build_from_triangles(piece, &sources, &parameters, triangles, built);
        let revision = self.structures.next_revision();
        let bottom = BottomLevel {
            structure,
            structure_byte_count: sizes.structure_byte_count,
            usage,
            geometries: sources.copy.geometries,
            triangles,
            compacted_size,
            revision,
        };
        if let Some(stood) = self.structures.name(build.target, Structure::Bottom(bottom)) {
            let after = base.moment();
            self.structures.let_go_of(&mut self.pool.ranges, stood, after);
        }
        if unasked && compacted_size.is_some() {
            let after = base.moment();
            self.may_be_compacted_unasked(build.target, revision, after);
        }
        self.counts.bottom_levels_built += 1;
        self.counts.triangles_built += triangle_count;
        self.counts.bottom_levels_built_as_the_target_of_an_update += u64::from(builds_the_target_of_an_update);
        Ok(())
    }

    fn note_an_update_of_nothing(&mut self, target: u64, source: u64) {
        if self.first_updates_of_nothing.len() < UPDATES_OF_NOTHING_KEPT {
            let in_a_block = |address: u64| self.structures.block_holding(address).is_some();
            self.first_updates_of_nothing.push(UpdateOfNothing {
                target,
                source,
                target_in_a_block_set_aside: in_a_block(target),
                source_in_a_block_set_aside: in_a_block(source),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::rays::memory::GameRange;

    use crate::rays::written_down::*;
    use crate::rays::builder_formats::written;
    use graphics_layer_metal::list::{BarrierScope, BufferHandle, Command};

    #[test]
    fn a_bottom_level_is_triangles_made_in_the_pool_and_a_build_from_them() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 0, (0, 0));
        let bottom = rays.structures().bottom_level_at(0x7000).unwrap().clone();
        let pool = rays.pool_of_triangles();
        let commands = base.ray_commands();
        // The stand-ins first, built once by the first list; then the call's own.
        assert!(matches!(
            commands[0],
            RayCommand::BuildBottomLevel {
                geometry_count: 1,
                refits: false,
                ..
            }
        ));
        assert!(matches!(
            commands[1],
            RayCommand::BuildTopLevel {
                most_instance_count: 64,
                ..
            }
        ));
        let copy_at = pool.offset_by(u64::from(bottom.triangles.offset));
        match commands[2] {
            RayCommand::MakeTriangles {
                indices,
                positions,
                triangles,
                threadgroup_count,
                ..
            } => {
                assert_eq!((indices, positions), (GpuAddress(0x7000_0000_5000), GpuAddress(0x7000_0000_6000)));
                assert_eq!((triangles, threadgroup_count), (copy_at.offset_by(16), 1));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(commands[3], RayCommand::MakeTriangles { triangles, .. } if triangles == copy_at.offset_by(16 + 4 * 36)));
        match commands[4] {
            RayCommand::BuildBottomLevel {
                structure,
                triangles,
                geometry_count,
                scratch,
                refits,
                ..
            } => {
                assert_eq!(
                    (structure, triangles, geometry_count, refits),
                    (bottom.structure.handle, copy_at.offset_by(16), 2, false)
                );
                assert_eq!(scratch.byte_count, 512);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(commands.len(), 5);
        // What the kernel was told of the first geometry: four triangles of sixteen-bit
        // indices, eight vertices, the transform as the game wrote it.
        let parameters = &base.uploads[0];
        let word = |index: usize| u32::from_le_bytes(parameters[4 * index..4 * index + 4].try_into().unwrap());
        assert_eq!((word(0), word(1), word(3), word(4), word(6), word(7)), (4, 1, 8, 6, 3, 24));
        assert_eq!(word(8 + 5), 5.0f32.to_bits());
        // The leading dwords a program finds the triangles by.
        let leading = &base.bytes_of(BufferHandle(1))[bottom.triangles.offset as usize..][..16];
        assert_eq!(
            leading,
            [2u32, 0, 4, 5].iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<_>>()
        );
        assert_eq!(
            base.asked_resident.iter().map(|(range, _)| *range).collect::<Vec<_>>(),
            vec![
                GameRange {
                    address: 0x6000,
                    byte_count: 7 * 12 + 12
                },
                GameRange {
                    address: 0x5000,
                    byte_count: 24
                }
            ]
        );
        assert_eq!(base.geometries_of_the_last_build(), bottom.geometries);
        assert_eq!(
            bottom
                .geometries
                .iter()
                .map(|geometry| (geometry.first_triangle, geometry.triangle_count, geometry.is_opaque))
                .collect::<Vec<_>>(),
            vec![(0, 4, true), (4, 1, false)]
        );
        assert_eq!(rays.counts().bottom_levels_built, 1);
    }

    /// Two calls of one function of the game: a wait for the triangles of all, and none between
    /// the builds. The sizes wait for all builds.
    #[test]
    fn bottom_levels_that_belong_together_are_built_side_by_side() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        memory.put(0x400, 0xA000u64.to_le_bytes().into_iter().chain([0; 8]).collect());
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 1, (0, 0));
        base.commands.clear();
        let inputs = |options: u32| written::inputs(1, options, 2, 0, 0x2000);
        memory.put(0x800, written::build(0x7000, &inputs(0x21), 0x7000, 0, (0, 0)));
        memory.put(0x900, written::build(0x7400, &inputs(2), 0, 0, (1, 0x400)));
        rays.build_called(&mut base, &memory, LIST, 0x800, 1);
        rays.build_called(&mut base, &memory, LIST, 0x900, 1);
        rays.piece_ends(&mut base);
        let order: Vec<&str> = base
            .commands
            .iter()
            .filter_map(|command| match command {
                Command::Barrier(barrier) if barrier.scope == BarrierScope::EncoderToEncoder => Some("wait"),
                Command::Ray(RayCommand::MakeTriangles { .. }) => Some("triangles"),
                Command::Ray(RayCommand::BuildBottomLevel { refits, .. }) => Some(if *refits { "refit" } else { "build" }),
                Command::Ray(RayCommand::WriteCompactedSize { .. }) => Some("size"),
                _ => None,
            })
            .collect();
        assert_eq!(
            order,
            [
                "wait", "triangles", "triangles", "triangles", "triangles", "wait", "refit", "build", "wait", "size", "size", "wait"
            ]
        );
    }

    #[test]
    fn memory_the_base_does_not_hold_refuses_the_structure_before_any_command() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        base.resident.remove(1);
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 0, (0, 0));
        assert!(rays.structures().at(0x7000).is_none());
        assert!(
            !base
                .ray_commands()
                .iter()
                .any(|command| matches!(command, RayCommand::MakeTriangles { .. }))
        );
        assert_eq!(base.made_structures.len(), 2, "the stand-ins alone");
        assert_eq!(rays.counts().refused[Refusal::VerticesNotResident.index()], 1);
    }

    #[test]
    fn an_update_refits_what_stands_from_triangles_made_anew_in_the_same_place() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 1, (0, 0));
        let stood = rays.structures().bottom_level_at(0x7000).unwrap().clone();
        let before = base.ray_commands().len();
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 0x21, (0, 0));
        let commands = base.ray_commands();
        assert!(matches!(commands[before], RayCommand::MakeTriangles { .. }));
        match commands[before + 2] {
            RayCommand::BuildBottomLevel {
                structure,
                refits,
                scratch,
                ..
            } => assert_eq!((structure, refits, scratch.byte_count), (stood.structure.handle, true, 256)),
            other => panic!("{other:?}"),
        }
        let stands = rays.structures().bottom_level_at(0x7000).unwrap();
        assert_ne!(stands.revision, stood.revision);
        assert_eq!(*stands, BottomLevel { revision: stands.revision, ..stood });
        assert_eq!(rays.counts().bottom_levels_refitted, 1);
        // An update of what was never built here ends the name and is counted, and the
        // first such are kept with their addresses for the report.
        build_bottom(&mut rays, &mut base, &mut memory, 0x7400, 0x21, (0, 0));
        assert!(rays.structures().at(0x7400).is_none());
        assert_eq!(rays.counts().refused[Refusal::NothingToUpdate.index()], 1);
        let kept = rays.first_updates_of_nothing();
        assert_eq!((kept.len(), kept[0].target, kept[0].source), (1, 0x7400, 0x7400));
    }

    /// The game keeps last frame's structure and makes this frame's at another address.
    #[test]
    fn an_update_into_another_structure_builds_it_and_the_next_one_there_refits_it() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 1, (0, 0));
        let source = rays.structures().bottom_level_at(0x7000).unwrap().clone();
        update_bottom_from(&mut rays, &mut base, &mut memory, 0x7400, 0x7000);
        let target = rays
            .structures()
            .bottom_level_at(0x7400)
            .expect("built from the source's shape")
            .clone();
        assert_ne!(target.structure.handle, source.structure.handle);
        assert_eq!(target.geometries, source.geometries);
        assert_eq!(rays.structures().bottom_level_at(0x7000), Some(&source), "the source stands on");
        let counts = rays.counts();
        assert_eq!(
            (
                counts.bottom_levels_built,
                counts.bottom_levels_built_as_the_target_of_an_update,
                counts.bottom_levels_refitted
            ),
            (2, 1, 0)
        );
        // Back and forth from then on: each target stands and is refitted where it is.
        let before = base.ray_commands().len();
        update_bottom_from(&mut rays, &mut base, &mut memory, 0x7000, 0x7400);
        update_bottom_from(&mut rays, &mut base, &mut memory, 0x7400, 0x7000);
        let refitted: Vec<_> = base.ray_commands()[before..]
            .iter()
            .filter_map(|command| match command {
                RayCommand::BuildBottomLevel { structure, refits, .. } => Some((*structure, *refits)),
                _ => None,
            })
            .collect();
        assert_eq!(refitted, [(source.structure.handle, true), (target.structure.handle, true)]);
        assert_eq!(rays.counts().refused, [0; Refusal::ALL.len()]);
    }

    #[test]
    fn a_device_that_gives_no_structure_refuses_and_leaves_the_pool_as_it_was() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        base.gives_no_structure = true;
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 0, (0, 0));
        assert_eq!(rays.counts().refused[Refusal::NoMemory.index()], 1);
        base.gives_no_structure = false;
        rays.commits_finished(&mut base);
        build_bottom(&mut rays, &mut base, &mut memory, 0x7000, 0, (0, 0));
        assert_eq!(rays.structures().bottom_level_at(0x7000).unwrap().triangles.offset, 48);
    }
}
