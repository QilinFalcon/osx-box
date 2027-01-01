//! The bytes one stage of a pipeline reads its arguments from, written by the layer whole
//! from what is bound and the stage's layout (`graphics_layer_metal::arguments::LaidOutStage`, which
//! the shader translation says once for a pipeline's stage).
//!
//! Every word is the layer's: a constant of the game, the place of a table in the layer's
//! heap of views, the slots that show a root buffer's memory there, the addresses of what
//! lies beside the heap, the table of the stage's fixed samplers. A view or a root buffer
//! the layer cannot give reads as nothing, counted where the heap is kept; a stage is not
//! staged, with the reason as a name (`NotStaged`), only where what it would read is not
//! known or could fault the GPU. No byte comes from anybody else.
//!
//! Ray tracing: an address of the ray structures is asked of `crate::rays` by the view that
//! names the top level (`RaysForLists`); where it has none, and for the words
//! `ThreadCount` and `AddressHalf`, the stage is refused with `NotStaged::OfRayTracing`.
use super::bound::{BoundArgument, BoundArguments, Parameter};
use super::host::Heaps;
use crate::platform::record_heap_object::start_of_the_visible_heap_holding;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::arguments::{
    AddressSource, FixedSampler, LaidOutParameter, LaidOutStage, RayAddress, WordSource,
};

/// Why a stage is not staged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotStaged {
    // In the order of `ALL`: a reason's number is its place there.
    /// The translation has no layout for the stage.
    NoLayout,
    NoHeapOfViews,
    NoHeapOfSamplers,
    NoTableOfFixedSamplers,
    /// A table of views the stage reads holds a slot that is not the layer's: the marks of
    /// such slots, one bit a mark (`crate::translation::view_entries::Mark`).
    ATableNotClean(u32),
    /// The table lies in no heap the host knows the start of.
    ATableInNoHeap,
    /// The program takes views by number, and a view's own slot holds what is not the
    /// layer's.
    ViewsByNumberWhileASlotHasNoKnownShape,
    /// The program reads a root buffer at its address, without a length: no program met.
    ARootBufferByItsAddress,
    /// A word or an address of ray tracing.
    OfRayTracing,
}

impl NotStaged {
    pub const ALL: [NotStaged; 9] = [
        Self::NoLayout,
        Self::NoHeapOfViews,
        Self::NoHeapOfSamplers,
        Self::NoTableOfFixedSamplers,
        Self::ATableNotClean(0),
        Self::ATableInNoHeap,
        Self::ViewsByNumberWhileASlotHasNoKnownShape,
        Self::ARootBufferByItsAddress,
        Self::OfRayTracing,
    ];

    /// The reason's place in `ALL`.
    pub fn index(self) -> usize {
        match self {
            Self::NoLayout => 0,
            Self::NoHeapOfViews => 1,
            Self::NoHeapOfSamplers => 2,
            Self::NoTableOfFixedSamplers => 3,
            Self::ATableNotClean(_) => 4,
            Self::ATableInNoHeap => 5,
            Self::ViewsByNumberWhileASlotHasNoKnownShape => 6,
            Self::ARootBufferByItsAddress => 7,
            Self::OfRayTracing => 8,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::NoLayout => "the translation has no layout for the stage",
            Self::NoHeapOfViews => "the layer has no heap of views",
            Self::NoHeapOfSamplers => "the layer has no heap of samplers",
            Self::NoTableOfFixedSamplers => "no table of the stage's fixed samplers",
            Self::ATableNotClean(_) => "a table of views with a slot that is not the layer's",
            Self::ATableInNoHeap => "a table in no heap whose start is known",
            Self::ViewsByNumberWhileASlotHasNoKnownShape => "views taken by number while a view's own slot holds nothing of a known shape",
            Self::ARootBufferByItsAddress => "a root buffer read at its address",
            Self::OfRayTracing => "a word or an address of ray tracing",
        }
    }
}

/// The word the game names the first entry of the heap with that a table lies in.
pub type StartOfTheHeapHolding<'asked> = &'asked dyn Fn(u64) -> Option<u64>;

/// The samplers of the layer for its lists: where the heap of samplers is, and where the
/// table of a stage's fixed samplers.
#[derive(Clone, Copy, Debug)]
pub struct SamplersForLists {
    pub heap: Option<GpuAddress>,
    /// Asked for every stage that has fixed samplers, with them in the order of the table.
    pub table_of: fn(&[FixedSampler]) -> Option<GpuAddress>,
}

/// A table among the arguments, held against the layer's heap of views.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableOfViews {
    /// Not in the heap of views: a table of samplers.
    InAnotherHeap,
    /// Every slot of it holds an entry of the layer's.
    Clean,
    /// One bit for every mark that stands in the way, by the mark's code.
    NotClean(u32),
}

/// Where the layer's heap of views, and what lies beside it, is for the GPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeapOfViews {
    pub entries: GpuAddress,
    pub strides: GpuAddress,
    /// By slot, the words a program finds that reads a view as numbers.
    pub read_as_numbers: GpuAddress,
    /// The table a program finds the game's memory by when it computes an address.
    pub memory_by_address: GpuAddress,
    pub written_pages: GpuAddress,
    /// The locks of 64-bit atomic operations, for a GPU that has none of its own.
    pub locks: GpuAddress,
}

/// Where a program finds a root buffer in the layer's heap of views: the slots that show
/// the memory it lies in, and its offset there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootBufferInTheHeap {
    pub slot_for_reading: u32,
    pub slot_for_writing: u32,
    pub offset: u32,
}

/// The heap of views of the layer for its lists (`crate::live::heap_of_views`).
#[derive(Clone, Copy, Debug)]
pub struct ViewsForLists {
    pub heap: HeapOfViews,
    /// Asked with the word the game names a table with, for every table a stage reads.
    pub table: fn(word: u64) -> TableOfViews,
    /// Asked with the address the game bound a root buffer at, 0 where it bound nothing.
    /// Where the layer's heap cannot show the buffer, the slots of the null buffers.
    pub root_buffer: fn(address: u64) -> RootBufferInTheHeap,
    /// How many slots that are a view's own hold what is not the layer's.
    pub own_slots_of_no_known_shape: fn() -> u32,
}

/// A view as a program is told of it: `view` entries into the table the game names `table`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewInATable {
    pub table: u64,
    pub view: u32,
}

/// An address of the ray structures asked for a stage. A top level is asked by the view that
/// names it; without one (no table bound there) the top level with nothing to hit is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RayAddressAsked {
    HeaderOfTheTopLevel(Option<ViewInATable>),
    TrianglesOfTheInstances(Option<ViewInATable>),
    PoolOfTriangles,
}

/// The ray structures of the layer, for its lists.
#[derive(Clone, Copy, Debug)]
pub struct RaysForLists {
    /// Nothing where the layer has no such address (yet): the command that asked is left out.
    pub address_of: fn(RayAddressAsked) -> Option<GpuAddress>,
}

/// What of the layer's own a list of the layer reads its arguments by.
#[derive(Clone, Copy, Debug)]
pub struct HeapsOfTheLayer {
    pub samplers: Option<SamplersForLists>,
    pub views: Option<ViewsForLists>,
    /// Nothing while the layer has no ray structures: a stage that traces is refused.
    pub rays: Option<RaysForLists>,
    /// The seconds between the last two frames shown, as the bits of a number of 32 bits.
    pub seconds_between_frames: fn() -> u32,
    /// Told of every stage that is not staged.
    pub told_of_a_refusal: fn(NotStaged),
}

/// Two runs do not differ by where their heaps are.
impl PartialEq for HeapsOfTheLayer {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for HeapsOfTheLayer {}

/// What a command says beside its arguments that a word of the bytes is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WordsOfTheCommand {
    /// The game's mask over a quad of two by two pixels, sixteen bits a pixel.
    pub quad_mask: u64,
}

impl WordsOfTheCommand {
    /// A command under no mask: every pixel is kept.
    pub const OF_NO_MASK: Self = Self { quad_mask: u64::MAX };

    /// One bit a pixel of the quad, set where any of the pixel's sixteen is: what a program
    /// reads for the mask.
    fn pixels_kept(self) -> u32 {
        (0..4).fold(0, |bits, pixel| {
            bits | u32::from(self.quad_mask >> (16 * pixel) & 0xffff != 0) << pixel
        })
    }
}

/// What came of staging one stage: its bytes are in the caller's buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Staged {
    /// The stage traces rays: it is given an address of the ray structures.
    pub traces: bool,
    /// The heaps the tables among the arguments are in.
    pub heaps: Heaps,
}

fn bound_for(bound: &BoundArguments, parameter: u8) -> Option<&BoundArgument> {
    // The last said for a parameter stands, as in the game's own order of sending.
    bound
        .iter()
        .rfind(|(of, _)| *of == Parameter(parameter))
        .map(|(_, argument)| argument)
}

struct Writing<'asked> {
    bound: &'asked BoundArguments,
    start_of_the_heap_holding: StartOfTheHeapHolding<'asked>,
    views: ViewsForLists,
    command: WordsOfTheCommand,
    seconds_between_frames: fn() -> u32,
    rays: Option<RaysForLists>,
}

impl Writing<'_> {
    fn root_buffer(&self, parameter: u8) -> RootBufferInTheHeap {
        let address = match bound_for(self.bound, parameter) {
            Some(BoundArgument::Buffer(address)) => *address,
            _ => 0,
        };
        (self.views.root_buffer)(address)
    }

    fn word(&self, source: WordSource) -> Result<u32, NotStaged> {
        Ok(match source {
            WordSource::Zero => 0,
            WordSource::Constant { parameter, word } => match bound_for(self.bound, parameter) {
                Some(BoundArgument::Constants(words)) => words.get(word as usize).copied().unwrap_or(0),
                _ => 0,
            },
            WordSource::TablePlace { parameter } => match bound_for(self.bound, parameter) {
                Some(BoundArgument::Table(table)) => {
                    if let TableOfViews::NotClean(marks) = (self.views.table)(*table) {
                        return Err(NotStaged::ATableNotClean(marks));
                    }
                    let start = (self.start_of_the_heap_holding)(*table).ok_or(NotStaged::ATableInNoHeap)?;
                    table.wrapping_sub(start) as u32
                }
                _ => 0,
            },
            WordSource::RootViewIndex { parameter, written: false } => self.root_buffer(parameter).slot_for_reading,
            WordSource::RootViewIndex { parameter, written: true } => self.root_buffer(parameter).slot_for_writing,
            WordSource::RootViewOffset { parameter } => self.root_buffer(parameter).offset,
            WordSource::FrameSeconds => (self.seconds_between_frames)(),
            WordSource::QuadMask => self.command.pixels_kept(),
            WordSource::AddressHalf { .. } | WordSource::ThreadCount => return Err(NotStaged::OfRayTracing),
        })
    }

    fn address(&self, source: AddressSource) -> Result<GpuAddress, NotStaged> {
        let heap = self.views.heap;
        Ok(match source {
            AddressSource::Zero => GpuAddress(0),
            AddressSource::StridesBySlot => heap.strides,
            AddressSource::PageTable => heap.memory_by_address,
            AddressSource::WrittenPages => heap.written_pages,
            AddressSource::ViewAddressesBySlot => heap.read_as_numbers,
            AddressSource::RootBuffer { .. } => return Err(NotStaged::ARootBufferByItsAddress),
            AddressSource::Writes => heap.locks,
            // Declared beside the locks by every program that takes them. None reads it: no program is
            // translated to note its writes (`Options::view_marks`).
            AddressSource::MarksBySlot => GpuAddress(0),
            AddressSource::Rays(address) => self.ray_address(address).ok_or(NotStaged::OfRayTracing)?,
        })
    }

    /// A program must not trace through an address nobody gave.
    fn ray_address(&self, address: RayAddress) -> Option<GpuAddress> {
        let view_in = |parameter, view| match bound_for(self.bound, parameter) {
            Some(BoundArgument::Table(table)) => Some(ViewInATable { table: *table, view }),
            _ => None,
        };
        (self.rays?.address_of)(match address {
            RayAddress::HeaderOfTheTopLevel { parameter, view } => RayAddressAsked::HeaderOfTheTopLevel(view_in(parameter, view)),
            RayAddress::TrianglesOfTheInstances { parameter, view } => RayAddressAsked::TrianglesOfTheInstances(view_in(parameter, view)),
            RayAddress::PoolOfTriangles => RayAddressAsked::PoolOfTriangles,
        })
    }
}

/// Writes the bytes of a stage laid out as `stage` behind each other into `into`, which ends
/// at a multiple of eight: words where they fall, addresses at multiples of eight, the table of the fixed
/// samplers last (`graphics_layer_metal::arguments`).
fn write(stage: &LaidOutStage, writing: &Writing<'_>, samplers: SamplersForLists, into: &mut Vec<u8>) -> Result<(), NotStaged> {
    if stage.takes_views_by_number && (writing.views.own_slots_of_no_known_shape)() != 0 {
        return Err(NotStaged::ViewsByNumberWhileASlotHasNoKnownShape);
    }
    let put_address = |into: &mut Vec<u8>, address: GpuAddress| {
        into.resize(into.len().next_multiple_of(size_of::<GpuAddress>()), 0);
        into.extend_from_slice(&address.0.to_le_bytes());
    };
    for parameter in &stage.parameters {
        match parameter {
            LaidOutParameter::Words(sources) => {
                for source in sources {
                    into.extend_from_slice(&writing.word(*source)?.to_le_bytes());
                }
            }
            LaidOutParameter::Address(source) => put_address(into, writing.address(*source)?),
        }
    }
    if !stage.fixed_samplers.is_empty() {
        let table = (samplers.table_of)(&stage.fixed_samplers).ok_or(NotStaged::NoTableOfFixedSamplers)?;
        put_address(into, table);
    }
    Ok(())
}

/// The bytes a stage laid out as `layout` reads its arguments from, behind what `into` holds,
/// which ends at a multiple of eight, and the heaps it reads. `into` is as it was for a stage
/// that is refused.
pub fn staged_arguments(
    layout: Option<&LaidOutStage>,
    bound: &BoundArguments,
    command: WordsOfTheCommand,
    into: &mut Vec<u8>,
    heaps: HeapsOfTheLayer,
) -> Result<Staged, NotStaged> {
    let held = into.len();
    let staged = (|| {
        let layout = layout.ok_or(NotStaged::NoLayout)?;
        let views = heaps.views.ok_or(NotStaged::NoHeapOfViews)?;
        let samplers = heaps.samplers.ok_or(NotStaged::NoHeapOfSamplers)?;
        let heap_of_samplers = samplers.heap.ok_or(NotStaged::NoHeapOfSamplers)?;
        let writing = Writing {
            bound,
            start_of_the_heap_holding: &start_of_the_visible_heap_holding,
            views,
            command,
            seconds_between_frames: heaps.seconds_between_frames,
            rays: heaps.rays,
        };
        write(layout, &writing, samplers, into)?;
        Ok(Staged {
            traces: layout.traces,
            heaps: Heaps {
                views: views.heap.entries,
                samplers: heap_of_samplers,
            },
        })
    })();
    if let Err(why) = staged {
        into.truncate(held);
        (heaps.told_of_a_refusal)(why);
    }
    staged
}

/// Heaps made up for tests of what stands on staged bytes: every table is clean, every
/// root buffer is found.
#[cfg(test)]
pub mod made_up {
    use super::*;

    pub const HEAP: HeapOfViews = HeapOfViews {
        entries: GpuAddress(0x6000_0000),
        strides: GpuAddress(0x6100_0000),
        read_as_numbers: GpuAddress(0x6200_0000),
        memory_by_address: GpuAddress(0x6300_0000),
        written_pages: GpuAddress(0x6400_0000),
        locks: GpuAddress(0x6500_0000),
    };
    pub const HEAP_OF_SAMPLERS: GpuAddress = GpuAddress(0x7000_0000);
    pub const TABLE_OF_FIXED_SAMPLERS: GpuAddress = GpuAddress(0x7000_0018);
    pub const SECONDS_BETWEEN_FRAMES: f32 = 0.25;

    fn root_buffer(address: u64) -> RootBufferInTheHeap {
        RootBufferInTheHeap {
            slot_for_reading: 40,
            slot_for_writing: 41,
            offset: address as u32 & 0xfff,
        }
    }

    pub const VIEWS: ViewsForLists = ViewsForLists {
        heap: HEAP,
        table: |_| TableOfViews::Clean,
        root_buffer,
        own_slots_of_no_known_shape: || 0,
    };

    pub const HEAPS: HeapsOfTheLayer = HeapsOfTheLayer {
        samplers: Some(SamplersForLists {
            heap: Some(HEAP_OF_SAMPLERS),
            table_of: |_| Some(TABLE_OF_FIXED_SAMPLERS),
        }),
        views: Some(VIEWS),
        seconds_between_frames: || SECONDS_BETWEEN_FRAMES.to_bits(),
        rays: None,
        told_of_a_refusal: |_| {},
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAP_START: u64 = 0x5000_0000;

    fn heap(table: u64) -> Option<u64> {
        (table >= HEAP_START).then_some(HEAP_START)
    }

    fn stage(words: Vec<WordSource>, addresses: Vec<AddressSource>) -> LaidOutStage {
        LaidOutStage {
            parameters: std::iter::once(LaidOutParameter::Words(words))
                .chain(addresses.into_iter().map(LaidOutParameter::Address))
                .collect(),
            takes_views_by_number: false,
            traces: false,
            fixed_samplers: Vec::new(),
        }
    }

    fn bound() -> BoundArguments {
        vec![
            (Parameter(0), BoundArgument::Table(HEAP_START + 0x140)),
            (Parameter(1), BoundArgument::Buffer(0x1_2345_6789)),
            (Parameter(2), BoundArgument::Constants(vec![7, 9])),
        ]
    }

    fn written_with(stage: &LaidOutStage, bound: &BoundArguments, views: ViewsForLists, quad_mask: u64) -> Result<Vec<u8>, NotStaged> {
        written_with_rays(stage, bound, views, quad_mask, None)
    }

    fn written_with_rays(
        stage: &LaidOutStage,
        bound: &BoundArguments,
        views: ViewsForLists,
        quad_mask: u64,
        rays: Option<RaysForLists>,
    ) -> Result<Vec<u8>, NotStaged> {
        let writing = Writing {
            bound,
            start_of_the_heap_holding: &heap,
            views,
            command: WordsOfTheCommand { quad_mask },
            seconds_between_frames: || 0.5f32.to_bits(),
            rays,
        };
        let samplers = SamplersForLists {
            heap: Some(made_up::HEAP_OF_SAMPLERS),
            table_of: |fixed| (fixed[0].words == [1, 2, 3, 4]).then_some(made_up::TABLE_OF_FIXED_SAMPLERS),
        };
        let mut bytes = Vec::new();
        write(stage, &writing, samplers, &mut bytes).map(|()| bytes)
    }

    fn written(stage: &LaidOutStage) -> Result<Vec<u8>, NotStaged> {
        written_with(stage, &bound(), made_up::VIEWS, u64::MAX)
    }

    fn words_of(bytes: &[u8]) -> Vec<u32> {
        bytes
            .chunks_exact(4)
            .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
            .collect()
    }

    #[test]
    fn every_word_the_game_says_is_written_and_a_word_nobody_reads_is_zero() {
        let stage = stage(
            vec![
                WordSource::Constant { parameter: 2, word: 1 },
                WordSource::TablePlace { parameter: 0 },
                WordSource::Zero,
                WordSource::Constant { parameter: 2, word: 5 },
                WordSource::Constant { parameter: 0, word: 0 },
                WordSource::TablePlace { parameter: 2 },
            ],
            Vec::new(),
        );
        assert_eq!(words_of(&written(&stage).unwrap()), [9, 0x140, 0, 0, 0, 0]);
    }

    #[test]
    fn a_root_buffer_is_the_slots_of_its_memory_and_its_offset_there() {
        let stage = stage(
            vec![
                WordSource::RootViewIndex {
                    parameter: 1,
                    written: false,
                },
                WordSource::RootViewIndex {
                    parameter: 1,
                    written: true,
                },
                WordSource::RootViewOffset { parameter: 1 },
                // Nothing bound there: asked with the address 0.
                WordSource::RootViewOffset { parameter: 7 },
            ],
            Vec::new(),
        );
        assert_eq!(words_of(&written(&stage).unwrap()), [40, 41, 0x789, 0]);
    }

    #[test]
    fn the_seconds_between_frames_and_the_pixels_the_mask_keeps_are_the_layers_words() {
        let stage = stage(vec![WordSource::FrameSeconds, WordSource::QuadMask], Vec::new());
        assert_eq!(words_of(&written(&stage).unwrap()), [0.5f32.to_bits(), 0xf]);
        // Pixels 0 and 2 keep some of their samples, 1 and 3 none.
        let masked = written_with(&stage, &bound(), made_up::VIEWS, 0x0000_0001_0000_8000).unwrap();
        assert_eq!(words_of(&masked)[1], 0b0101);
        assert_eq!(words_of(&written_with(&stage, &bound(), made_up::VIEWS, 0).unwrap())[1], 0);
    }

    #[test]
    fn the_addresses_are_of_what_lies_beside_the_layers_heap() {
        let stage = stage(
            Vec::new(),
            vec![
                AddressSource::StridesBySlot,
                AddressSource::PageTable,
                AddressSource::WrittenPages,
                AddressSource::ViewAddressesBySlot,
                AddressSource::Zero,
                AddressSource::MarksBySlot,
                AddressSource::Writes,
            ],
        );
        let bytes = written(&stage).unwrap();
        let addresses: Vec<u64> = bytes
            .chunks_exact(8)
            .map(|word| u64::from_le_bytes(word.try_into().unwrap()))
            .collect();
        let heap = made_up::HEAP;
        assert_eq!(
            addresses,
            [
                heap.strides.0,
                heap.memory_by_address.0,
                heap.written_pages.0,
                heap.read_as_numbers.0,
                0,
                0,
                heap.locks.0
            ]
        );
    }

    #[test]
    fn the_table_of_fixed_samplers_stands_last_and_a_stage_without_one_is_refused() {
        let mut with_samplers = stage(vec![WordSource::Zero], Vec::new());
        with_samplers.fixed_samplers = vec![FixedSampler {
            words: [1, 2, 3, 4],
            compares: false,
        }];
        let bytes = written(&with_samplers).unwrap();
        assert_eq!(bytes[bytes.len() - 8..], made_up::TABLE_OF_FIXED_SAMPLERS.0.to_le_bytes());
        with_samplers.fixed_samplers[0].words = [9; 4];
        assert_eq!(written(&with_samplers), Err(NotStaged::NoTableOfFixedSamplers));
    }

    #[test]
    fn a_table_that_is_not_clean_or_lies_in_no_heap_refuses_the_stage() {
        let stage = stage(vec![WordSource::TablePlace { parameter: 0 }], Vec::new());
        let not_clean = ViewsForLists {
            table: |_| TableOfViews::NotClean(0b100),
            ..made_up::VIEWS
        };
        assert_eq!(
            written_with(&stage, &bound(), not_clean, u64::MAX),
            Err(NotStaged::ATableNotClean(0b100))
        );
        let of_samplers = ViewsForLists {
            table: |_| TableOfViews::InAnotherHeap,
            ..made_up::VIEWS
        };
        assert_eq!(words_of(&written_with(&stage, &bound(), of_samplers, u64::MAX).unwrap()), [0x140]);
        let below_every_heap = vec![(Parameter(0), BoundArgument::Table(0x1000))];
        assert_eq!(
            written_with(&stage, &below_every_heap, made_up::VIEWS, u64::MAX),
            Err(NotStaged::ATableInNoHeap)
        );
    }

    #[test]
    fn views_by_number_are_refused_only_while_an_own_slot_has_no_known_shape() {
        let mut by_number = stage(vec![WordSource::Zero], Vec::new());
        by_number.takes_views_by_number = true;
        assert!(written(&by_number).is_ok());
        let one_slot_has_none = ViewsForLists {
            own_slots_of_no_known_shape: || 1,
            ..made_up::VIEWS
        };
        assert_eq!(
            written_with(&by_number, &bound(), one_slot_has_none, u64::MAX),
            Err(NotStaged::ViewsByNumberWhileASlotHasNoKnownShape)
        );
    }

    #[test]
    fn the_addresses_of_ray_structures_are_asked_by_the_view_that_names_the_top_level() {
        fn address_of(asked: RayAddressAsked) -> Option<GpuAddress> {
            let named = Some(ViewInATable {
                table: HEAP_START + 0x140,
                view: 3,
            });
            Some(GpuAddress(match asked {
                RayAddressAsked::HeaderOfTheTopLevel(view) if view == named => 0x100,
                RayAddressAsked::TrianglesOfTheInstances(view) if view == named => 0x200,
                // No table is bound at parameter 4: the top level with nothing to hit.
                RayAddressAsked::HeaderOfTheTopLevel(None) => 0x300,
                RayAddressAsked::PoolOfTriangles => 0x400,
                _ => return None,
            }))
        }
        let tracing = |last: RayAddress| {
            stage(
                Vec::new(),
                vec![
                    AddressSource::Rays(RayAddress::HeaderOfTheTopLevel { parameter: 0, view: 3 }),
                    AddressSource::Rays(RayAddress::TrianglesOfTheInstances { parameter: 0, view: 3 }),
                    AddressSource::Rays(RayAddress::HeaderOfTheTopLevel { parameter: 4, view: 0 }),
                    AddressSource::Rays(last),
                ],
            )
        };
        let rays = Some(RaysForLists { address_of });
        let bytes = written_with_rays(&tracing(RayAddress::PoolOfTriangles), &bound(), made_up::VIEWS, u64::MAX, rays).unwrap();
        let address_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        assert_eq!(
            [address_at(0), address_at(8), address_at(16), address_at(24)],
            [0x100, 0x200, 0x300, 0x400]
        );
        // One address the layer has not: the whole stage is refused.
        let of_another_view = RayAddress::TrianglesOfTheInstances { parameter: 0, view: 4 };
        assert_eq!(
            written_with_rays(&tracing(of_another_view), &bound(), made_up::VIEWS, u64::MAX, rays),
            Err(NotStaged::OfRayTracing)
        );
    }

    #[test]
    fn what_the_layer_cannot_give_refuses_the_stage_by_name() {
        let refused = |words: Vec<WordSource>, addresses: Vec<AddressSource>| written(&stage(words, addresses)).unwrap_err();
        assert_eq!(refused(vec![WordSource::ThreadCount], Vec::new()), NotStaged::OfRayTracing);
        assert_eq!(
            refused(vec![WordSource::AddressHalf { parameter: 1, high: true }], Vec::new()),
            NotStaged::OfRayTracing
        );
        assert_eq!(
            refused(Vec::new(), vec![AddressSource::Rays(RayAddress::PoolOfTriangles)]),
            NotStaged::OfRayTracing,
            "no ray structures of the layer's"
        );
        assert_eq!(
            refused(
                Vec::new(),
                vec![AddressSource::RootBuffer {
                    parameter: 1,
                    written: false
                }]
            ),
            NotStaged::ARootBufferByItsAddress
        );
        for (place, reason) in NotStaged::ALL.into_iter().enumerate() {
            assert_eq!(reason.index(), place);
        }
    }
}
