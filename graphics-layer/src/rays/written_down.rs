//! A base for the tests of the builder's calls, which gives memory from the heap, numbers what
//! it makes and writes down what it is told; and a small scene of the game to build from.
use super::base::{Base, LayerBuffer, ListOfTheGame, Moment, UseOnTheGpu};
use super::builder::Rays;
use super::memory::GameRange;
use crate::rays::builder_formats::written;
use crate::rays::memory::PiecesOfMemory;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::list::BufferHandle;
use graphics_layer_metal::list::{Command, UploadOffset};
use graphics_layer_metal::ray_structures::StructureMaker;
use graphics_layer_metal::ray_structures::{MadeStructure, StructureHandle, StructureShape, StructureSizes};
use graphics_layer_metal::ray_words::RayCommand;
use std::ptr::NonNull;

pub(super) const LIST: ListOfTheGame = ListOfTheGame(0x11);
pub(super) const POOL_BYTE_COUNT: u32 = 1 << 20;
pub(super) const SCRATCH_BYTE_COUNT: u64 = 1 << 16;

/// A base that gives memory from the heap, numbers what it makes and writes down what it
/// is told.
#[derive(Default)]
pub(super) struct WrittenDown {
    pub(super) commands: Vec<Command>,
    pub(super) uploads: Vec<Vec<u8>>,
    pub(super) buffers: Vec<(BufferHandle, &'static mut [u8])>,
    pub(super) made_structures: Vec<(StructureHandle, u64)>,
    pub(super) given_back_structures: Vec<StructureHandle>,
    pub(super) given_back_buffers: Vec<BufferHandle>,
    pub(super) calls_ended: Vec<ListOfTheGame>,
    /// Ranges of the game's memory the GPU has; any other is not resident.
    pub(super) resident: Vec<GameRange>,
    pub(super) asked_resident: Vec<(GameRange, UseOnTheGpu)>,
    pub(super) knows_no_list: bool,
    pub(super) gives_no_structure: bool,
    /// Whether the device keeps bottom levels as bytes, and whether it then refuses the bytes it is shown.
    pub(super) keeps_structures: bool,
    pub(super) takes_no_kept_bytes: bool,
    pub(super) now: u64,
    pub(super) has_run_up_to: u64,
}

impl StructureMaker for WrittenDown {
    fn sizes_of(&mut self, shape: &StructureShape) -> Option<StructureSizes> {
        let units = match shape {
            StructureShape::Bottom { triangle_counts, .. } => triangle_counts.iter().map(|count| u64::from(*count)).sum::<u64>(),
            StructureShape::Top { most_instance_count, .. } => u64::from(*most_instance_count),
        };
        Some(StructureSizes {
            structure_byte_count: 1000 + 100 * units,
            build_scratch_byte_count: 300 + units,
            refit_scratch_byte_count: 100,
        })
    }

    fn make_structure(&mut self, byte_count: u64) -> Option<MadeStructure> {
        if self.gives_no_structure {
            return None;
        }
        let handle = StructureHandle(self.made_structures.len() as u64 + 1);
        self.made_structures.push((handle, byte_count));
        Some(MadeStructure {
            handle,
            resource_id: 0x1000 + handle.0,
        })
    }

    fn keeps_structures(&mut self) -> bool {
        self.keeps_structures
    }

    fn takes_kept_bytes(&mut self, _: u64) -> bool {
        self.keeps_structures && !self.takes_no_kept_bytes
    }
}

impl Base for WrittenDown {
    fn resident(&mut self, _: ListOfTheGame, range: GameRange, how: UseOnTheGpu) -> Option<GpuAddress> {
        self.asked_resident.push((range, how));
        let held = self
            .resident
            .iter()
            .any(|held| held.holds(range.address) && held.holds(range.address + range.byte_count - 1));
        held.then_some(GpuAddress(0x7000_0000_0000 + range.address))
    }

    fn make_buffer(&mut self, byte_count: u64) -> Option<LayerBuffer> {
        let handle = BufferHandle(self.buffers.len() as u64 + 1);
        let bytes = Box::leak(vec![0u8; byte_count as usize].into_boxed_slice());
        let buffer = LayerBuffer {
            handle,
            address: GpuAddress(handle.0 << 32),
            byte_count,
            bytes: NonNull::new(bytes.as_mut_ptr()).unwrap(),
        };
        self.buffers.push((handle, bytes));
        Some(buffer)
    }

    fn give_back_buffer(&mut self, buffer: BufferHandle) {
        self.given_back_buffers.push(buffer);
    }

    fn give_back_structure(&mut self, structure: StructureHandle) {
        self.given_back_structures.push(structure);
    }

    fn record(&mut self, _: ListOfTheGame, command: Command) -> bool {
        if self.knows_no_list {
            return false;
        }
        self.commands.push(command);
        true
    }

    fn upload(&mut self, _: ListOfTheGame, bytes: &[u8]) -> Option<UploadOffset> {
        self.uploads.push(bytes.to_vec());
        Some(UploadOffset(16 * self.uploads.len() as u32))
    }

    fn call_ended(&mut self, list: ListOfTheGame) {
        self.calls_ended.push(list);
    }

    fn moment(&mut self) -> Moment {
        Moment(self.now)
    }

    fn lists_run_up_to(&self) -> Moment {
        Moment(self.has_run_up_to)
    }
}

impl WrittenDown {
    /// The ray commands but the geometries, which `geometries` gives.
    pub(super) fn ray_commands(&self) -> Vec<RayCommand> {
        self.commands
            .iter()
            .filter_map(|command| match command {
                Command::Ray(RayCommand::GeometryOfTheNextBottomLevel(_)) => None,
                Command::Ray(ray) => Some(*ray),
                _ => None,
            })
            .collect()
    }

    /// The geometries recorded right in front of the last build of a bottom level.
    pub(super) fn geometries_of_the_last_build(&self) -> Vec<graphics_layer_metal::ray_structures::GeometryTriangles> {
        let build = self
            .commands
            .iter()
            .rposition(|command| matches!(command, Command::Ray(RayCommand::BuildBottomLevel { .. })))
            .unwrap();
        let mut geometries: Vec<_> = self.commands[..build]
            .iter()
            .rev()
            .map_while(|command| {
                if let Command::Ray(RayCommand::GeometryOfTheNextBottomLevel(geometry)) = command {
                    Some(*geometry)
                } else {
                    None
                }
            })
            .collect();
        geometries.reverse();
        geometries
    }

    pub(super) fn bytes_of(&self, buffer: BufferHandle) -> &[u8] {
        self.buffers
            .iter()
            .find(|(handle, _)| *handle == buffer)
            .map(|(_, bytes)| &**bytes)
            .unwrap()
    }
}

/// A scene of the game: one bottom level of two geometries (indexed floats, and nothing),
/// described at 0x2000, with its buffers at 0x5000 and 0x6000.
pub(super) fn scene() -> PiecesOfMemory {
    let mut memory = PiecesOfMemory::default();
    let mut descriptions = written::geometry(1, 0x3000, (57, 6), (12, 8), 0x5000, 0x6000, 12);
    descriptions.extend(written::geometry(0, 0, (0, 6), (0, 0), 0, 0, 12));
    memory.put(0x2000, descriptions);
    memory.put(0x3000, (0..12u32).flat_map(|index| (index as f32).to_le_bytes()).collect());
    memory
}

/// The scene with the bytes of its buffers, which the key of a bottom level's inputs reads: 24 bytes of
/// indices and 96 of vertices, every vertex byte `vertex_byte`.
pub(super) fn scene_with_its_buffers(vertex_byte: u8) -> PiecesOfMemory {
    let mut memory = scene();
    memory.put(0x5000, (0..24).collect());
    memory.put(0x6000, vec![vertex_byte; 96]);
    memory
}

pub(super) fn held() -> Vec<GameRange> {
    vec![
        GameRange {
            address: 0x5000,
            byte_count: 0x100,
        },
        GameRange {
            address: 0x6000,
            byte_count: 0x100,
        },
        GameRange {
            address: 0xA000,
            byte_count: 8,
        },
    ]
}

pub(super) fn started() -> (Rays, WrittenDown) {
    let mut base = WrittenDown {
        resident: held(),
        now: 5,
        ..WrittenDown::default()
    };
    let rays = Rays::new(&mut base, POOL_BYTE_COUNT, SCRATCH_BYTE_COUNT).unwrap();
    (rays, base)
}

/// Puts a build call of one bottom level at `target` at 0x100 and answers it.
pub(super) fn build_bottom(
    rays: &mut Rays,
    base: &mut WrittenDown,
    memory: &mut PiecesOfMemory,
    target: u64,
    options: u32,
    asked: (u32, u64),
) {
    let inputs = written::inputs(1, options, 2, 0, 0x2000);
    memory.0.retain(|(address, _)| *address != 0x100);
    memory.put(
        0x100,
        written::build(target, &inputs, if options & 0x20 != 0 { target } else { 0 }, 0, asked),
    );
    rays.build_called(base, memory, LIST, 0x100, 1);
    rays.piece_ends(base);
}

/// An update that may be updated again, of the scene's bottom level, from `source` into `target`.
pub(super) fn update_bottom_from(rays: &mut Rays, base: &mut WrittenDown, memory: &mut PiecesOfMemory, target: u64, source: u64) {
    let inputs = written::inputs(1, 0x21, 2, 0, 0x2000);
    memory.0.retain(|(address, _)| *address != 0x100);
    memory.put(0x100, written::build(target, &inputs, source, 0, (0, 0)));
    rays.build_called(base, memory, LIST, 0x100, 1);
    rays.piece_ends(base);
}

pub(super) fn build_top(rays: &mut Rays, base: &mut WrittenDown, memory: &mut PiecesOfMemory, target: u64, bottom_levels: &[u64]) {
    let records: Vec<u8> = bottom_levels
        .iter()
        .flat_map(|bottom| written::instance([0.0; 12], 7, 0xFF, 3, 1, *bottom))
        .collect();
    memory.0.retain(|(address, _)| *address != 0x100 && *address != 0x9000);
    memory.put(0x9000, records);
    memory.put(
        0x100,
        written::build(target, &written::inputs(0, 0, bottom_levels.len() as u32, 0, 0x9000), 0, 0, (0, 0)),
    );
    rays.build_called(base, memory, LIST, 0x100, 1);
    rays.piece_ends(base);
}
