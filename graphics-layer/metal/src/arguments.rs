//! The argument buffer of a translated shader: the root parameters of the title's program, in
//! their order, as the shader reads them at buffer index 2 (docs/graphics-interface/layer-spec.md section 63).
//!
//! A block of constants takes four bytes a word, where it falls. An address takes eight bytes
//! at the next multiple of eight. The table of static samplers is an address and comes last.
use crate::GpuAddress;
use crate::list::RenderStage;

const CONSTANT_WORD_BYTE_COUNT: usize = 4;
const ADDRESS_BYTE_COUNT: usize = 8;

/// A place in the argument table of a compute encoder or of one stage of a render encoder:
/// what the host's translated programs read there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArgumentTableIndex {
    ResourceHeap = 0,
    SamplerHeap = 1,
    ArgumentBuffer = 2,
    /// Only for a pipeline the host made of a geometry program, which runs as an object and a
    /// mesh stage: the numbers of the draw, read by the object stage. Their layout is the
    /// host's. For a draw from a record it is the address of the record.
    GeometryDraw = 4,
    /// For the same pipelines, read by the object and the mesh stage: the sizes of the
    /// threadgroups and where the indices are, in the host's layout.
    GeometryDrawInfo = 5,
    /// For a geometry pipeline whose vertex program reads vertex buffers, read by the object
    /// stage, which fetches the vertices itself: for each of the game's vertex buffer slots the
    /// address, the byte count and the stride of the buffer, in the translation's layout.
    GeometryVertexBuffers = 6,
}

impl ArgumentTableIndex {
    /// How many places every argument table has: those that every program reads.
    pub const COUNT: u64 = 3;
    /// How many buffer bindings the tables of the object and the mesh stage need for the places
    /// of a geometry pipeline.
    pub const COUNT_WITH_GEOMETRY: u64 = 7;

    const ALL: [ArgumentTableIndex; 6] = [
        Self::ResourceHeap,
        Self::SamplerHeap,
        Self::ArgumentBuffer,
        Self::GeometryDraw,
        Self::GeometryDrawInfo,
        Self::GeometryVertexBuffers,
    ];

    pub fn from_index(index: u64) -> Option<ArgumentTableIndex> {
        Self::ALL.into_iter().find(|known| *known as u64 == index)
    }

    /// Whether programs of `stage` read this place; no stage is a compute program.
    pub fn is_read_by(self, stage: Option<RenderStage>) -> bool {
        match self {
            Self::ResourceHeap | Self::SamplerHeap | Self::ArgumentBuffer => true,
            Self::GeometryDraw | Self::GeometryVertexBuffers => stage == Some(RenderStage::Object),
            Self::GeometryDrawInfo => matches!(stage, Some(RenderStage::Object | RenderStage::Mesh)),
        }
    }
}

/// One root parameter of a program, as the shader's argument buffer holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Argument {
    /// Words the shader reads as they are: root constants, a table's place in the heap.
    Constants { word_count: u32 },
    /// The address of a root buffer or of a table.
    Address,
    /// The address of the table of the program's static samplers.
    StaticSamplers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentValue<'words> {
    Constants(&'words [u32]),
    Address(GpuAddress),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentError {
    /// The static samplers' table must be the last argument.
    StaticSamplersNotLast {
        argument_index: usize,
    },
    ValueCountDiffers {
        argument_count: usize,
        value_count: usize,
    },
    /// A value of another kind than its argument, or constants of another length.
    ValueDoesNotFit {
        argument_index: usize,
    },
    DestinationTooShort {
        needed_byte_count: usize,
        given_byte_count: usize,
    },
}

/// Where each argument of a program stands in its argument buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArgumentLayout {
    arguments: Vec<Argument>,
    byte_offsets: Vec<usize>,
    byte_count: usize,
}

impl ArgumentLayout {
    pub fn of(arguments: &[Argument]) -> Result<Self, ArgumentError> {
        let mut byte_offsets = Vec::with_capacity(arguments.len());
        let mut byte_count: usize = 0;
        for (argument_index, argument) in arguments.iter().enumerate() {
            let is_last = argument_index + 1 == arguments.len();
            let argument_byte_count = match argument {
                Argument::Constants { word_count } => *word_count as usize * CONSTANT_WORD_BYTE_COUNT,
                Argument::StaticSamplers if !is_last => return Err(ArgumentError::StaticSamplersNotLast { argument_index }),
                Argument::Address | Argument::StaticSamplers => {
                    byte_count = byte_count.next_multiple_of(ADDRESS_BYTE_COUNT);
                    ADDRESS_BYTE_COUNT
                }
            };
            byte_offsets.push(byte_count);
            byte_count += argument_byte_count;
        }
        Ok(Self {
            arguments: arguments.to_vec(),
            byte_offsets,
            byte_count,
        })
    }

    pub fn byte_count(&self) -> usize {
        self.byte_count
    }

    pub fn byte_offsets(&self) -> &[usize] {
        &self.byte_offsets
    }

    /// Writes the values of the arguments to the start of `destination`; the bytes between
    /// them are set to zero.
    pub fn write(&self, values: &[ArgumentValue<'_>], destination: &mut [u8]) -> Result<(), ArgumentError> {
        if values.len() != self.arguments.len() {
            return Err(ArgumentError::ValueCountDiffers {
                argument_count: self.arguments.len(),
                value_count: values.len(),
            });
        }
        let given_byte_count = destination.len();
        let buffer = destination.get_mut(..self.byte_count).ok_or(ArgumentError::DestinationTooShort {
            needed_byte_count: self.byte_count,
            given_byte_count,
        })?;
        // Everything is checked before anything is written.
        for (argument_index, (argument, value)) in self.arguments.iter().zip(values).enumerate() {
            let fits = match (argument, value) {
                (Argument::Constants { word_count }, ArgumentValue::Constants(words)) => words.len() == *word_count as usize,
                (Argument::Address | Argument::StaticSamplers, ArgumentValue::Address(_)) => true,
                _ => false,
            };
            if !fits {
                return Err(ArgumentError::ValueDoesNotFit { argument_index });
            }
        }
        buffer.fill(0);
        for (byte_offset, value) in self.byte_offsets.iter().zip(values) {
            match value {
                ArgumentValue::Constants(words) => {
                    let block = &mut buffer[*byte_offset..*byte_offset + words.len() * CONSTANT_WORD_BYTE_COUNT];
                    for (bytes, word) in block.as_chunks_mut::<CONSTANT_WORD_BYTE_COUNT>().0.iter_mut().zip(*words) {
                        *bytes = word.to_le_bytes();
                    }
                }
                ArgumentValue::Address(address) => {
                    buffer[*byte_offset..*byte_offset + ADDRESS_BYTE_COUNT].copy_from_slice(&address.0.to_le_bytes());
                }
            }
        }
        Ok(())
    }
}

/// Where the argument buffer of one stage of a pipeline gets each of its words: what the
/// stage's translated program says, and nothing of what is bound. Said once for a pipeline's
/// stage by whoever translated the program, and kept with the pipeline.
///
/// The parameters a stage sees, in their order; the address of the table of the stage's
/// fixed samplers closes the buffer where the stage has any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaidOutStage {
    pub parameters: Vec<LaidOutParameter>,
    /// In the order of the entries of their table.
    pub fixed_samplers: Vec<FixedSampler>,
    /// The program takes views from the heap itself, at indices it computes: it reads slots
    /// that no table among its arguments names.
    pub takes_views_by_number: bool,
    /// The program traces rays, through a structure its arguments name or one of the heap.
    pub traces: bool,
}

/// A sampler fixed in a program: the four words the program carries for it, and whether the
/// program samples with comparison through it, which only its translation knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FixedSampler {
    pub words: [u32; 4],
    pub compares: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaidOutParameter {
    Words(Vec<WordSource>),
    Address(AddressSource),
}

/// What one word of a block of constants holds. `parameter` is the number of the parameter
/// of the program, as the game counts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordSource {
    /// No program reads the word.
    Zero,
    /// A word of the parameter's constants.
    Constant { parameter: u8, word: u32 },
    /// The byte offset of the parameter's table in its heap.
    TablePlace { parameter: u8 },
    /// Half of the address of the parameter's buffer in the game's memory.
    AddressHalf { parameter: u8, high: bool },
    /// The heap index of the raw view over the memory that holds the parameter's buffer.
    RootViewIndex { parameter: u8, written: bool },
    /// The offset of the parameter's buffer in the memory that view is over.
    RootViewOffset { parameter: u8 },
    /// The threads of a dispatch counted in threads, in one dimension.
    ThreadCount,
    /// The seconds between the last two frames shown.
    FrameSeconds,
    /// Which pixels of a quad of four the game's mask keeps.
    QuadMask,
}

/// What an address in the argument buffer is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressSource {
    /// A parameter nothing stands for.
    Zero,
    /// The parameter's buffer in the game's memory.
    RootBuffer { parameter: u8, written: bool },
    /// The strides of the buffer views, by slot of the heap of views.
    StridesBySlot,
    /// The table programs read the game's memory by address through.
    PageTable,
    /// The bitmap of the pages programs have written.
    WrittenPages,
    /// The addresses of the buffer views, by slot.
    ViewAddressesBySlot,
    /// The marks of written views, by slot.
    MarksBySlot,
    /// The bitmap of the views programs have written.
    Writes,
    /// What a program that traces rays reads of the layer's ray structures.
    Rays(RayAddress),
}

/// An address a program that traces rays is given. A top level is named as the game names it
/// to the program: by a view in a table of its arguments, `view` entries into the table of
/// `parameter`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RayAddress {
    /// The header of the top level: its resource id, and where one word for each instance is.
    HeaderOfTheTopLevel { parameter: u8, view: u32 },
    /// For each instance of that top level, where the triangles of its bottom level lie in
    /// the pool.
    TrianglesOfTheInstances { parameter: u8, view: u32 },
    /// The pool of the triangles of all bottom levels.
    PoolOfTriangles,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_stand_where_they_fall_and_addresses_at_multiples_of_eight() {
        let layout = ArgumentLayout::of(&[
            Argument::Constants { word_count: 1 },
            Argument::Address,
            Argument::Constants { word_count: 3 },
            Argument::Constants { word_count: 2 },
            Argument::StaticSamplers,
        ])
        .unwrap();
        assert_eq!(layout.byte_offsets(), &[0, 8, 16, 28, 40]);
        assert_eq!(layout.byte_count(), 48);
    }

    #[test]
    fn no_arguments_need_no_buffer() {
        assert_eq!(ArgumentLayout::of(&[]).unwrap().byte_count(), 0);
    }

    #[test]
    fn static_samplers_anywhere_but_last_are_refused() {
        assert_eq!(
            ArgumentLayout::of(&[Argument::StaticSamplers, Argument::Address]),
            Err(ArgumentError::StaticSamplersNotLast { argument_index: 0 })
        );
    }

    #[test]
    fn values_are_written_at_their_offsets_with_zeroes_between() {
        let layout = ArgumentLayout::of(&[Argument::Constants { word_count: 1 }, Argument::Address]).unwrap();
        let mut buffer = [0xFFu8; 20];
        let values = [
            ArgumentValue::Constants(&[0x0403_0201]),
            ArgumentValue::Address(GpuAddress(0x1122_3344_5566_7788)),
        ];
        layout.write(&values, &mut buffer).unwrap();
        assert_eq!(
            buffer,
            [
                1, 2, 3, 4, 0, 0, 0, 0, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0xFF, 0xFF, 0xFF, 0xFF
            ]
        );
    }

    #[test]
    fn values_that_do_not_fit_are_refused_and_nothing_is_written() {
        let layout = ArgumentLayout::of(&[Argument::Constants { word_count: 2 }, Argument::Address]).unwrap();
        let mut buffer = [0xFFu8; 16];
        let wrong_kind = [ArgumentValue::Address(GpuAddress(1)), ArgumentValue::Address(GpuAddress(2))];
        assert_eq!(
            layout.write(&wrong_kind, &mut buffer),
            Err(ArgumentError::ValueDoesNotFit { argument_index: 0 })
        );
        let wrong_length = [ArgumentValue::Constants(&[1]), ArgumentValue::Address(GpuAddress(2))];
        assert_eq!(
            layout.write(&wrong_length, &mut buffer),
            Err(ArgumentError::ValueDoesNotFit { argument_index: 0 })
        );
        assert_eq!(
            layout.write(&wrong_length[..1], &mut buffer),
            Err(ArgumentError::ValueCountDiffers {
                argument_count: 2,
                value_count: 1
            })
        );
        assert_eq!(
            layout.write(&wrong_kind, &mut buffer[..8]),
            Err(ArgumentError::DestinationTooShort {
                needed_byte_count: 16,
                given_byte_count: 8
            })
        );
        assert_eq!(buffer, [0xFFu8; 16]);
    }
}
