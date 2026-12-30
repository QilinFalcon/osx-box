//! What a record of the game's heap of views shows, as the entry a translated program reads
//! there (`docs/graphics-layer/argument-tables.md`, step E). The words are what the game said when it had the
//! record made; this turns them into what a slot of the layer's heap holds, or into the
//! reason why the slot is not the layer's.
//!
//! The stride word is of what the game said alone, whether or not anything stands behind
//! the view: constants are read in words; a view of a buffer in its elements (words for a
//! raw view, the structure for one of structures, the texel for one of a format, never 0),
//! with two bits for a format of whole numbers; anything else has 0, which a program reads
//! as "no buffer here".
use super::target_formats::pixel_format_of_a_colour_target;
use crate::resources::texture::Format;
use graphics_layer_metal::pixel_format::ColourPixelFormat;
use graphics_layer_metal::view_heap::{KindOfNumbers, TextureShape};

/// The bytes of a word, by which raw views and constants count.
const WORD_BYTE_COUNT: u32 = 4;

/// The format of a view of a buffer that has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatSaid {
    /// The format's number as the game said it.
    pub number: u32,
    pub texel_byte_count: u32,
    pub numbers: KindOfNumbers,
}

/// The elements a view of a buffer shows, as the game said them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementsSaid {
    pub first: u64,
    pub count: u32,
    /// The bytes of one structure; 0 for a view that is not of structures.
    pub structure_byte_count: u32,
    /// Read as words, whatever the format.
    pub raw: bool,
    /// Nothing for a view without a format, or one the host knows no texel size of.
    pub format: Option<FormatSaid>,
}

/// What the game said a record shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordSaid {
    Constants {
        address: u64,
        byte_count: u32,
    },
    /// Elements of memory: `memory_byte_count` bytes at `address`.
    BufferOfMemory {
        address: u64,
        memory_byte_count: u64,
        elements: ElementsSaid,
        written: bool,
    },
    /// A view on a resource, with the dimension of a buffer, whose memory the host does not
    /// say.
    BufferOfAResource {
        written: bool,
    },
    Texture {
        written: bool,
        shape: TextureShape,
        numbers: KindOfNumbers,
    },
    /// No resource and no memory, with the dimension of a buffer.
    NothingOfABuffer {
        elements: ElementsSaid,
    },
    NothingOfATexture {
        shape: TextureShape,
        numbers: KindOfNumbers,
    },
    /// An acceleration structure of ray tracing, by the game's address of it.
    RayStructure {
        address: u64,
    },
    /// None of these.
    SomethingElse,
}

impl RecordSaid {
    pub const KIND_NAMES: [&'static str; 8] = [
        "constants",
        "a buffer of memory",
        "a buffer of a resource whose memory is not said",
        "a texture",
        "nothing, of a buffer",
        "nothing, of a texture",
        "something else",
        "a ray structure",
    ];

    /// Where the kind's name stands in `KIND_NAMES`.
    pub fn kind_index(&self) -> usize {
        match self {
            RecordSaid::Constants { .. } => 0,
            RecordSaid::BufferOfMemory { .. } => 1,
            RecordSaid::BufferOfAResource { .. } => 2,
            RecordSaid::Texture { .. } => 3,
            RecordSaid::NothingOfABuffer { .. } => 4,
            RecordSaid::NothingOfATexture { .. } => 5,
            RecordSaid::SomethingElse => 6,
            RecordSaid::RayStructure { .. } => 7,
        }
    }
}

/// The two bits of the stride word a program reads for a format of whole numbers: the
/// translation's, asked once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BitsOfTheStrideWord {
    pub whole_numbers: u32,
    pub with_a_sign: u32,
}

impl BitsOfTheStrideWord {
    fn of(self, numbers: KindOfNumbers) -> u32 {
        match numbers {
            KindOfNumbers::Fractions => 0,
            KindOfNumbers::WholeWithoutSign => self.whole_numbers,
            KindOfNumbers::WholeWithSign => self.whole_numbers | self.with_a_sign,
        }
    }

    /// The kind of numbers a program reads through a slot with that stride word.
    pub fn numbers_of(self, stride_word: u32) -> KindOfNumbers {
        match (stride_word & self.whole_numbers != 0, stride_word & self.with_a_sign != 0) {
            (false, _) => KindOfNumbers::Fractions,
            (true, false) => KindOfNumbers::WholeWithoutSign,
            (true, true) => KindOfNumbers::WholeWithSign,
        }
    }
}

/// Bytes of the game a program reads through a slot. `byte_count` 0: a buffer of nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferShown {
    pub address: u64,
    pub byte_count: u64,
    /// Never 0.
    pub stride_word: u32,
    /// The view has a format: a program reads it through a texture buffer of that format
    /// over the bytes.
    pub format: Option<FormatSaid>,
}

impl BufferShown {
    /// The texture buffer a program reads the bytes through, for a view with a format:
    /// Metal's format of the same layout, and how many texels. Nothing where Metal has no
    /// such format (the formats of three numbers of 32 bits among them: no copy is made to
    /// widen them), or where the texel the game's side said is not that format's.
    pub fn texture_buffer(&self) -> Option<(ColourPixelFormat, u64)> {
        let said = self.format?;
        let format = pixel_format_of_a_colour_target(Format(u8::try_from(said.number).ok()?)).ok()?;
        let texel_byte_count = format.byte_count_of_a_texel();
        (texel_byte_count == u64::from(said.texel_byte_count)).then_some((format, self.byte_count / texel_byte_count))
    }
}

/// What a slot is to hold for a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewShown {
    Buffer(BufferShown),
    /// A texture: its entry is its owner's to give.
    Texture {
        shape: TextureShape,
        numbers: KindOfNumbers,
    },
    /// Nothing, for a program that reads a texture of that shape there.
    NothingOfATexture {
        shape: TextureShape,
        numbers: KindOfNumbers,
    },
    /// A ray structure, by the game's address of it. Its slot holds the address of the header
    /// of the top level that stands there, for a program that takes it from the heap; a stage
    /// whose arguments name it is given the same by whoever keeps the structures.
    RayStructure {
        address: u64,
    },
}

/// Why a slot is not the layer's: a stage that reads it is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotTheLayers {
    // In the order of `ALL`: a reason's number is its place there.
    /// Nobody told the layer of the record: unknown is never clean.
    NotHeard,
    /// A texture none of the layer's owners of textures has.
    ATextureOfNoOwner,
    /// A view of a texture, or a copy of one, whose record lies in no heap: a change of the
    /// texture would not find it.
    ATextureWhoseRecordLiesInNoHeap,
    ABufferOfAResource,
    /// A view with a format over memory whose buffer is not the layer's own.
    ATypedBufferNotInACommit,
    /// A view with a format the layer has no texture buffer for: Metal has no format of
    /// the same layout, or the bytes begin where the device lets none begin, or the device
    /// refused.
    ATypedBufferWithoutATextureBuffer,
    /// Neither raw, nor of structures, nor of a format.
    ABufferOfNoElementSize,
    SomethingElse,
    /// The bytes are in no commit and no mapping the layer has an address for.
    InNoMemoryOfTheLayers,
    /// The bytes start in a commit or a mapping and run past its end: no one address with
    /// that byte count.
    PastTheEndOfItsMemory,
    /// The game's fill left raw memory in the slot of the context.
    RawMemoryLeftByTheFill,
    /// The table: nobody was heard writing its first slot.
    NoFillHeard,
    /// The table: its first slot was last written by a call that makes or copies a record,
    /// not by a fill. A table the game prepared; how many slots it has is not known here.
    ATableWrittenByCalls,
}

impl NotTheLayers {
    pub const ALL: [Self; 13] = [
        Self::NotHeard,
        Self::ATextureOfNoOwner,
        Self::ATextureWhoseRecordLiesInNoHeap,
        Self::ABufferOfAResource,
        Self::ATypedBufferNotInACommit,
        Self::ATypedBufferWithoutATextureBuffer,
        Self::ABufferOfNoElementSize,
        Self::SomethingElse,
        Self::InNoMemoryOfTheLayers,
        Self::PastTheEndOfItsMemory,
        Self::RawMemoryLeftByTheFill,
        Self::NoFillHeard,
        Self::ATableWrittenByCalls,
    ];

    /// Whether a slot marked so holds nothing of the shape a program reads there: for a view
    /// of a texture one texel of the view's own shape and kind of numbers, for a view of a
    /// buffer no bytes. A stage that reads it is staged and finds nothing. For the others
    /// what a program reads there is not known, a read through a texture of another shape
    /// is not known to be safe on the GPU, and the stage is refused.
    pub const fn reads_as_nothing_of_its_shape(self) -> bool {
        matches!(
            self,
            Self::ATextureOfNoOwner
                | Self::ATextureWhoseRecordLiesInNoHeap
                | Self::ABufferOfAResource
                | Self::ATypedBufferNotInACommit
                | Self::ATypedBufferWithoutATextureBuffer
                | Self::ABufferOfNoElementSize
                | Self::InNoMemoryOfTheLayers
                | Self::PastTheEndOfItsMemory
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::NotHeard => "a record nobody told the layer of",
            Self::ATextureOfNoOwner => "a texture none of the layer's owners has",
            Self::ATextureWhoseRecordLiesInNoHeap => "a view of a texture whose record lies in no heap",
            Self::ABufferOfAResource => "a buffer of a resource whose memory is not said",
            Self::ATypedBufferNotInACommit => "a view with a format over memory that is no commit of the layer's",
            Self::ATypedBufferWithoutATextureBuffer => "a view with a format the layer has no texture buffer for",
            Self::ABufferOfNoElementSize => "a buffer with no size of an element",
            Self::SomethingElse => "a record that says something else",
            Self::InNoMemoryOfTheLayers => "a buffer in no memory the layer has an address for",
            Self::PastTheEndOfItsMemory => "a buffer that runs past the end of its commit or mapping",
            Self::RawMemoryLeftByTheFill => "raw memory the game's fill left",
            Self::NoFillHeard => "a table nobody was heard writing",
            Self::ATableWrittenByCalls => "a table written by calls and not by a fill",
        }
    }
}

/// The mark kept beside the heap for every slot: whose the slot's entry is. A fill copies
/// the mark with the entry, and a table is clean when every slot of it is the layer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    NotTheLayers(NotTheLayers),
    /// What the slot holds in the layer's heap is what a program is to read.
    TheLayers,
}

impl Mark {
    /// How many marks there are; the bit of a mark in the word of a table is its code.
    pub const COUNT: usize = NotTheLayers::ALL.len() + 1;
    const THE_LAYERS: u8 = NotTheLayers::ALL.len() as u8;

    /// A slot nobody wrote reads as code 0: not heard.
    pub fn code(self) -> u8 {
        match self {
            Mark::NotTheLayers(reason) => reason as u8,
            Mark::TheLayers => Self::THE_LAYERS,
        }
    }

    /// Whether a stage that reads a slot marked so is refused.
    pub const fn refuses_a_stage(self) -> bool {
        match self {
            Mark::NotTheLayers(reason) => !reason.reads_as_nothing_of_its_shape(),
            Mark::TheLayers => false,
        }
    }

    pub fn of_code(code: u8) -> Mark {
        match NotTheLayers::ALL.get(usize::from(code)) {
            Some(reason) => Mark::NotTheLayers(*reason),
            None if code == Self::THE_LAYERS => Mark::TheLayers,
            None => Mark::NotTheLayers(NotTheLayers::NotHeard),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mark::NotTheLayers(reason) => reason.name(),
            Mark::TheLayers => "the layer's",
        }
    }
}

/// The stride word of the elements of a view of a buffer; nothing where they have no size.
fn stride_word_of(elements: &ElementsSaid, bits: BitsOfTheStrideWord) -> Option<(u32, Option<FormatSaid>)> {
    match elements {
        ElementsSaid { raw: true, .. } => Some((WORD_BYTE_COUNT, None)),
        ElementsSaid {
            structure_byte_count: 1.., ..
        } => Some((elements.structure_byte_count, None)),
        ElementsSaid {
            format: Some(format @ FormatSaid { texel_byte_count: 1.., .. }),
            ..
        } => Some((format.texel_byte_count | bits.of(format.numbers), Some(*format))),
        _ => None,
    }
}

/// What a record shows, or why the slot is not the layer's.
pub fn of_said(said: &RecordSaid, bits: BitsOfTheStrideWord) -> Result<ViewShown, NotTheLayers> {
    let no_bytes = |stride_word, format| {
        ViewShown::Buffer(BufferShown {
            address: 0,
            byte_count: 0,
            stride_word,
            format,
        })
    };
    match *said {
        RecordSaid::Constants { address: 0, .. } | RecordSaid::Constants { byte_count: 0, .. } => Ok(no_bytes(WORD_BYTE_COUNT, None)),
        RecordSaid::Constants { address, byte_count } => Ok(ViewShown::Buffer(BufferShown {
            address,
            byte_count: u64::from(byte_count),
            stride_word: WORD_BYTE_COUNT,
            format: None,
        })),
        RecordSaid::BufferOfMemory {
            address,
            memory_byte_count,
            elements,
            ..
        } => {
            let (stride_word, format) = stride_word_of(&elements, bits).ok_or(NotTheLayers::ABufferOfNoElementSize)?;
            let element_byte_count = match format {
                Some(format) => format.texel_byte_count,
                None => stride_word,
            };
            // A view never shows more than its memory has.
            let first_byte = elements.first.saturating_mul(u64::from(element_byte_count)).min(memory_byte_count);
            let byte_count = (u64::from(elements.count) * u64::from(element_byte_count)).min(memory_byte_count - first_byte);
            crate::rays::solid_count::a_view_of_structures(address + first_byte, elements.structure_byte_count, byte_count);
            Ok(ViewShown::Buffer(BufferShown {
                address: address + first_byte,
                byte_count,
                stride_word,
                format,
            }))
        }
        RecordSaid::NothingOfABuffer { elements } => {
            let (stride_word, format) = stride_word_of(&elements, bits).ok_or(NotTheLayers::ABufferOfNoElementSize)?;
            Ok(no_bytes(stride_word, format))
        }
        RecordSaid::BufferOfAResource { .. } => Err(NotTheLayers::ABufferOfAResource),
        RecordSaid::Texture { shape, numbers, .. } => Ok(ViewShown::Texture { shape, numbers }),
        RecordSaid::NothingOfATexture { shape, numbers } => Ok(ViewShown::NothingOfATexture { shape, numbers }),
        RecordSaid::RayStructure { address } => Ok(ViewShown::RayStructure { address }),
        RecordSaid::SomethingElse => Err(NotTheLayers::SomethingElse),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(number: u32, texel_byte_count: u32, byte_count: u64) -> BufferShown {
        BufferShown {
            address: 0x1000,
            byte_count,
            stride_word: texel_byte_count,
            format: Some(FormatSaid {
                number,
                texel_byte_count,
                numbers: KindOfNumbers::Fractions,
            }),
        }
    }

    #[test]
    fn a_typed_view_is_read_through_metals_format_of_the_same_layout_or_not_at_all() {
        assert_eq!(typed(42, 4, 64).texture_buffer(), Some((ColourPixelFormat::R32Uint, 16)));
        assert_eq!(typed(10, 8, 20).texture_buffer(), Some((ColourPixelFormat::Rgba16Float, 2)));
        // Three numbers of 32 bits, a texel of another size than the format's, a number past
        // sga's, and a view without a format.
        for none in [typed(6, 12, 48), typed(42, 2, 64), typed(0x1_002A, 4, 64)] {
            assert_eq!(none.texture_buffer(), None);
        }
        assert_eq!(
            BufferShown {
                format: None,
                ..typed(42, 4, 64)
            }
            .texture_buffer(),
            None
        );
    }

    #[test]
    fn the_kind_of_numbers_comes_back_from_the_stride_word() {
        for numbers in KindOfNumbers::ALL {
            assert_eq!(BITS.numbers_of(16 | BITS.of(numbers)), numbers);
        }
    }

    const BITS: BitsOfTheStrideWord = BitsOfTheStrideWord {
        whole_numbers: 1 << 31,
        with_a_sign: 1 << 30,
    };

    fn elements(first: u64, count: u32) -> ElementsSaid {
        ElementsSaid {
            first,
            count,
            structure_byte_count: 0,
            raw: false,
            format: None,
        }
    }

    fn of_memory(elements: ElementsSaid) -> RecordSaid {
        RecordSaid::BufferOfMemory {
            address: 0x1000,
            memory_byte_count: 0x100,
            elements,
            written: false,
        }
    }

    fn buffer(address: u64, byte_count: u64, stride_word: u32) -> Result<ViewShown, NotTheLayers> {
        Ok(ViewShown::Buffer(BufferShown {
            address,
            byte_count,
            stride_word,
            format: None,
        }))
    }

    #[test]
    fn constants_are_read_as_words_from_their_address_also_where_there_are_none() {
        let said = |address, byte_count| RecordSaid::Constants { address, byte_count };
        assert_eq!(of_said(&said(0x4000, 256), BITS), buffer(0x4000, 256, 4));
        assert_eq!(of_said(&said(0, 256), BITS), buffer(0, 0, 4));
        assert_eq!(of_said(&said(0x4000, 0), BITS), buffer(0, 0, 4));
    }

    #[test]
    fn structures_start_at_their_first_element_and_take_their_own_size() {
        let said = of_memory(ElementsSaid {
            structure_byte_count: 24,
            ..elements(2, 3)
        });
        assert_eq!(of_said(&said, BITS), buffer(0x1000 + 48, 72, 24));
    }

    #[test]
    fn a_raw_view_counts_in_words_whatever_else_it_says() {
        let said = of_memory(ElementsSaid {
            raw: true,
            structure_byte_count: 24,
            ..elements(1, 8)
        });
        assert_eq!(of_said(&said, BITS), buffer(0x1004, 32, 4));
    }

    #[test]
    fn a_view_shows_no_more_than_its_memory_has() {
        let said = of_memory(ElementsSaid {
            raw: true,
            ..elements(0x30, u32::MAX)
        });
        assert_eq!(of_said(&said, BITS), buffer(0x10c0, 0x40, 4));
        let past = of_memory(ElementsSaid {
            raw: true,
            ..elements(u64::MAX, 4)
        });
        assert_eq!(of_said(&past, BITS), buffer(0x1100, 0, 4));
    }

    #[test]
    fn a_view_with_a_format_counts_in_texels_and_says_the_kind_of_its_numbers() {
        let format = |numbers| FormatSaid {
            number: 42,
            texel_byte_count: 8,
            numbers,
        };
        let said = |numbers| {
            of_memory(ElementsSaid {
                format: Some(format(numbers)),
                ..elements(2, 4)
            })
        };
        let shown = |numbers, stride_word| {
            Ok(ViewShown::Buffer(BufferShown {
                address: 0x1010,
                byte_count: 32,
                stride_word,
                format: Some(format(numbers)),
            }))
        };
        assert_eq!(of_said(&said(KindOfNumbers::Fractions), BITS), shown(KindOfNumbers::Fractions, 8));
        assert_eq!(
            of_said(&said(KindOfNumbers::WholeWithoutSign), BITS),
            shown(KindOfNumbers::WholeWithoutSign, 8 | 1 << 31)
        );
        assert_eq!(
            of_said(&said(KindOfNumbers::WholeWithSign), BITS),
            shown(KindOfNumbers::WholeWithSign, 8 | 3 << 30)
        );
    }

    #[test]
    fn nothing_of_a_buffer_has_the_stride_of_what_was_said_and_no_bytes() {
        let raw = RecordSaid::NothingOfABuffer {
            elements: ElementsSaid {
                raw: true,
                ..elements(0, 0)
            },
        };
        assert_eq!(of_said(&raw, BITS), buffer(0, 0, 4));
        let of_structures = RecordSaid::NothingOfABuffer {
            elements: ElementsSaid {
                structure_byte_count: 0x7fc,
                ..elements(5, 9)
            },
        };
        assert_eq!(of_said(&of_structures, BITS), buffer(0, 0, 0x7fc));
    }

    #[test]
    fn what_has_no_element_size_or_says_something_else_is_not_the_layers() {
        assert_eq!(of_said(&of_memory(elements(0, 4)), BITS), Err(NotTheLayers::ABufferOfNoElementSize));
        let texel_of_no_bytes = ElementsSaid {
            format: Some(FormatSaid {
                number: 1,
                texel_byte_count: 0,
                numbers: KindOfNumbers::Fractions,
            }),
            ..elements(0, 4)
        };
        assert_eq!(
            of_said(&of_memory(texel_of_no_bytes), BITS),
            Err(NotTheLayers::ABufferOfNoElementSize)
        );
        assert_eq!(
            of_said(&RecordSaid::NothingOfABuffer { elements: elements(0, 0) }, BITS),
            Err(NotTheLayers::ABufferOfNoElementSize)
        );
        assert_eq!(
            of_said(&RecordSaid::BufferOfAResource { written: true }, BITS),
            Err(NotTheLayers::ABufferOfAResource)
        );
        assert_eq!(of_said(&RecordSaid::SomethingElse, BITS), Err(NotTheLayers::SomethingElse));
    }

    #[test]
    fn a_ray_structure_is_the_layers_and_keeps_the_games_address_of_it() {
        assert_eq!(
            of_said(&RecordSaid::RayStructure { address: 0x7_1234_0000 }, BITS),
            Ok(ViewShown::RayStructure { address: 0x7_1234_0000 })
        );
    }

    #[test]
    fn a_texture_and_nothing_of_one_keep_their_shape_and_kind_of_numbers() {
        let (shape, numbers) = (TextureShape::Cube, KindOfNumbers::WholeWithoutSign);
        assert_eq!(
            of_said(
                &RecordSaid::Texture {
                    written: false,
                    shape,
                    numbers
                },
                BITS
            ),
            Ok(ViewShown::Texture { shape, numbers })
        );
        assert_eq!(
            of_said(&RecordSaid::NothingOfATexture { shape, numbers }, BITS),
            Ok(ViewShown::NothingOfATexture { shape, numbers })
        );
    }

    #[test]
    fn every_mark_has_a_code_of_its_own_and_an_unknown_code_is_not_heard() {
        for code in 0..Mark::COUNT as u8 {
            assert_eq!(Mark::of_code(code).code(), code);
        }
        assert_eq!(Mark::of_code(0), Mark::NotTheLayers(NotTheLayers::NotHeard));
        assert_eq!(Mark::of_code(200), Mark::NotTheLayers(NotTheLayers::NotHeard));
    }

    #[test]
    fn a_stage_is_refused_only_for_a_slot_whose_shape_is_not_known() {
        let refusing: Vec<NotTheLayers> = NotTheLayers::ALL
            .into_iter()
            .filter(|reason| Mark::NotTheLayers(*reason).refuses_a_stage())
            .collect();
        assert_eq!(
            refusing,
            [
                NotTheLayers::NotHeard,
                NotTheLayers::SomethingElse,
                NotTheLayers::RawMemoryLeftByTheFill,
                NotTheLayers::NoFillHeard,
                NotTheLayers::ATableWrittenByCalls,
            ]
        );
        assert!(!Mark::TheLayers.refuses_a_stage());
        for (place, reason) in NotTheLayers::ALL.into_iter().enumerate() {
            assert_eq!(reason as usize, place);
        }
    }
}
