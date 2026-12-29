//! The words of a recorded list, whatever its commands are: the header, how a command and its
//! operands are laid out, and the list's own upload bytes.
//!
//! Format: two header words (the format mark, the count of all words of the list), then the
//! commands. A command is one word with its kind in the low half and the count of its operands
//! in the high half, followed by the operands, one word each.

use crate::counted::Counted;
use crate::render_pass::TextureHandle;
use crate::{Address, GpuAddress};

/// "SEAML4" and the version of the format.
pub const FORMAT_MARK: u64 = 0x5345_414D_4C34_0001;
pub(crate) const HEADER_WORD_COUNT: usize = 2;
pub(crate) const WORD_COUNT_HEADER_INDEX: usize = 1;
pub(crate) const OPERAND_COUNT_SHIFT: u32 = 32;
const KIND_MASK: u64 = (1 << OPERAND_COUNT_SHIFT) - 1;

/// Every piece of a list's upload bytes starts at a multiple of this (the alignment of an
/// address in an argument buffer, with room to spare).
pub const UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT: usize = 16;

/// A place in a list's own upload bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UploadOffset(pub u32);

/// The place of one word in the words of a finished list: an operand that was left open
/// (`crate::Address::Late`) and waits for its address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AddressWord(u32);

impl AddressWord {
    /// The index into `RecordedList::words`.
    pub fn index_in_words(self) -> usize {
        self.0 as usize
    }
}

/// Where the operands that a command left open stand in the finished list, by what each
/// addresses. Nothing for an operand the command does not have or that was known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LateWords {
    pub index_buffer: Option<AddressWord>,
    pub vertex_buffer: Option<AddressWord>,
    /// The bytes a copy reads from a buffer and those it writes to one (`list::BufferBytes`):
    /// the word of the buffer; the word of the first byte follows it.
    pub source_bytes: Option<AddressWord>,
    pub target_bytes: Option<AddressWord>,
}

/// The word at `index_in_words`, for a test that says where it expects one.
#[cfg(test)]
pub(crate) fn address_word_at(index_in_words: usize) -> AddressWord {
    AddressWord(index_in_words as u32)
}

/// Where the operands of a command just written stand.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OperandWords {
    first: usize,
}

impl OperandWords {
    /// The word of operand `operand_index`, if `address` left it open.
    /// The word of the buffer of `bytes`, the operand `operand_index`, if they were left open.
    pub(crate) fn late_bytes(self, operand_index: usize, bytes: crate::list::BufferBytes) -> Option<AddressWord> {
        let word_index = u32::try_from(self.first + operand_index).ok()?;
        (bytes == crate::list::BufferBytes::LATE).then_some(AddressWord(word_index))
    }

    pub(crate) fn late(self, operand_index: usize, address: Address) -> Option<AddressWord> {
        let word_index = u32::try_from(self.first + operand_index).ok()?;
        (address == Address::Late).then_some(AddressWord(word_index))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListError {
    NotAList,
    WordCountDiffers {
        declared: u64,
        given: usize,
    },
    /// A command says it has more operands than the list has words left.
    Truncated {
        word_index: usize,
    },
    UnknownCommand {
        word_index: usize,
        kind: u64,
    },
    WrongOperandCount {
        word_index: usize,
    },
    /// An operand that is none of the values its command takes.
    BadOperand {
        word_index: usize,
    },
}

/// A finished list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedList {
    words: Vec<u64>,
    upload_bytes: Vec<u8>,
    counted: Counted,
    a_program_traces: bool,
    place: u64,
    textures_written: Vec<(u64, TextureHandle)>,
}

impl RecordedList {
    /// What the list holds, counted while it was recorded.
    pub fn counted(&self) -> &Counted {
        &self.counted
    }

    /// Whether the list has to wait for the ray structures built before it. The stage that builds
    /// writes structures, which programs that trace and the list's own ray commands read, and
    /// compacted sizes, which the game takes with a copy between buffers. All other work may
    /// run beside the builds.
    pub fn waits_for_ray_structures(&self) -> bool {
        self.a_program_traces || self.counted.ray_commands != 0 || self.counted.buffer_copies != 0
    }

    /// The list with a word of its recorder's, which says where the work comes from to
    /// whoever describes the list, and names it in a capture of Metal's.
    pub fn from_the_place(mut self, place: u64) -> Self {
        self.place = place;
        self
    }

    /// The list with what its recorder says its programs write, for whoever describes the
    /// list: each texture with a word for where the work that writes it comes from. It does
    /// not cross to the native side.
    pub fn with_the_textures_its_programs_write(mut self, textures: Vec<(u64, TextureHandle)>) -> Self {
        self.textures_written = textures;
        self
    }

    /// What `with_the_textures_its_programs_write` was given; nothing where it was not.
    pub fn textures_its_programs_write(&self) -> &[(u64, TextureHandle)] {
        &self.textures_written
    }

    /// The word of `from_the_place`; 0 where none was given.
    pub fn place(&self) -> u64 {
        self.place
    }

    /// The commands, as they cross to the native side.
    pub fn words(&self) -> &[u64] {
        &self.words
    }

    /// The list's own upload bytes, which cross with the commands.
    pub fn upload_bytes(&self) -> &[u8] {
        &self.upload_bytes
    }

    /// Writes the address an operand waited for. A submitter that keeps the words elsewhere
    /// writes the same value at `AddressWord::index_in_words` of its copy.
    pub fn fill(&mut self, word: AddressWord, address: GpuAddress) {
        self.words[word.index_in_words()] = address.0;
    }
}

/// Collects the words and the upload bytes of one list.
#[derive(Clone, Debug)]
pub(crate) struct ListWriter {
    words: Vec<u64>,
    upload_bytes: Vec<u8>,
    /// What the recorders have written so far, counted by them.
    pub(crate) counted: Counted,
    /// A program of the list traces rays, as its recorder said.
    pub(crate) a_program_traces: bool,
}

impl ListWriter {
    pub(crate) fn new() -> Self {
        Self {
            words: vec![FORMAT_MARK, 0],
            upload_bytes: Vec::new(),
            counted: Counted::default(),
            a_program_traces: false,
        }
    }

    /// A zeroed piece of the list's upload bytes to fill in, and its place. Nothing if the
    /// list's upload bytes would outgrow what an offset can name.
    pub(crate) fn upload(&mut self, byte_count: usize) -> Option<(&mut [u8], UploadOffset)> {
        let start = self.upload_bytes.len().next_multiple_of(UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT);
        let end = start.checked_add(byte_count)?;
        let offset = UploadOffset(u32::try_from(start).ok()?);
        u32::try_from(end).ok()?;
        self.upload_bytes.resize(end, 0);
        Some((&mut self.upload_bytes[start..], offset))
    }

    /// `byte_count` bytes of the upload bytes from `offset` on, as they stand now.
    pub(crate) fn uploaded(&self, offset: UploadOffset, byte_count: usize) -> &[u8] {
        &self.upload_bytes[offset.0 as usize..][..byte_count]
    }

    /// As `upload`, for a piece that shares no stretch of `apart_byte_count` bytes with any
    /// other piece: it starts at a multiple of that and the next piece starts at one.
    pub(crate) fn upload_apart(&mut self, byte_count: usize, apart_byte_count: usize) -> Option<(&mut [u8], UploadOffset)> {
        let start = self.upload_bytes.len().checked_next_multiple_of(apart_byte_count)?;
        let end = start.checked_add(byte_count)?.checked_next_multiple_of(apart_byte_count)?;
        let offset = UploadOffset(u32::try_from(start).ok()?);
        u32::try_from(end).ok()?;
        self.upload_bytes.resize(end, 0);
        Some((&mut self.upload_bytes[start..start + byte_count], offset))
    }

    pub(crate) fn push_command(&mut self, kind: u64, operands: &[u64]) -> OperandWords {
        self.words.push(kind | (operands.len() as u64) << OPERAND_COUNT_SHIFT);
        let first = self.words.len();
        self.words.extend_from_slice(operands);
        OperandWords { first }
    }

    /// Writes `operands` over those of the first command, if that is one of `kind` with as
    /// many operands. Whether it was.
    pub(crate) fn write_over_the_first_command(&mut self, kind: u64, operands: &[u64]) -> bool {
        let head = kind | (operands.len() as u64) << OPERAND_COUNT_SHIFT;
        let first = HEADER_WORD_COUNT + 1;
        if self.words.get(HEADER_WORD_COUNT) != Some(&head) || self.words.len() < first + operands.len() {
            return false;
        }
        self.words[first..first + operands.len()].copy_from_slice(operands);
        true
    }

    pub(crate) fn has_no_command(&self) -> bool {
        self.words.len() == HEADER_WORD_COUNT
    }

    pub(crate) fn finish(mut self) -> RecordedList {
        self.words[WORD_COUNT_HEADER_INDEX] = self.words.len() as u64;
        RecordedList {
            words: self.words,
            upload_bytes: self.upload_bytes,
            counted: self.counted,
            a_program_traces: self.a_program_traces,
            place: 0,
            textures_written: Vec::new(),
        }
    }
}

/// One command of a list as its words say it, before anything is known of its kind.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RawCommand<'words> {
    pub(crate) kind: u64,
    pub(crate) operands: &'words [u64],
    /// Where the command starts in the list, for errors.
    pub(crate) word_index: usize,
}

impl RawCommand<'_> {
    pub(crate) fn bad_operand(&self) -> ListError {
        ListError::BadOperand {
            word_index: self.word_index,
        }
    }

    pub(crate) fn wrong_operand_count(&self) -> ListError {
        ListError::WrongOperandCount {
            word_index: self.word_index,
        }
    }

    pub(crate) fn unknown(&self) -> ListError {
        ListError::UnknownCommand {
            word_index: self.word_index,
            kind: self.kind,
        }
    }

    /// An operand that must fit 32 bits.
    pub(crate) fn count(&self, word: u64) -> Result<u32, ListError> {
        u32::try_from(word).map_err(|_| self.bad_operand())
    }

    /// The refusal of an operand, as the result of reading it.
    pub(crate) fn refuse<Value>(&self) -> Result<Value, ListError> {
        Err(self.bad_operand())
    }

    /// An operand that is the word of one of the known values.
    pub(crate) fn one_of<Value: Copy>(&self, word: u64, known: &[Value], word_of: fn(Value) -> u64) -> Result<Value, ListError> {
        known
            .iter()
            .copied()
            .find(|value| word_of(*value) == word)
            .ok_or(self.bad_operand())
    }

    /// An operand that says yes or no.
    pub(crate) fn flag(&self, word: u64) -> Result<bool, ListError> {
        match word {
            0 => Ok(false),
            1 => Ok(true),
            _ => self.refuse(),
        }
    }

    /// A value of 32 bits that is a number: not infinite, not NaN.
    pub(crate) fn finite_float(&self, word: u64) -> Result<f32, ListError> {
        let value = f32::from_bits(self.count(word)?);
        if value.is_finite() { Ok(value) } else { self.refuse() }
    }

    /// A value of 64 bits that is a number: not infinite, not NaN.
    pub(crate) fn finite_double(&self, word: u64) -> Result<f64, ListError> {
        let value = f64::from_bits(word);
        if value.is_finite() { Ok(value) } else { self.refuse() }
    }

    /// Words that must be zero because nothing reads them.
    pub(crate) fn unused(&self, words: &[u64]) -> Result<(), ListError> {
        if words.iter().all(|word| *word == 0) {
            Ok(())
        } else {
            self.refuse()
        }
    }

    /// An operand that names `byte_count` bytes of the upload bytes that come with the list,
    /// from a multiple of `alignment_byte_count` on.
    pub(crate) fn upload_piece(
        &self,
        word: u64,
        byte_count: usize,
        alignment_byte_count: usize,
        upload_byte_count: usize,
    ) -> Result<UploadOffset, ListError> {
        let inside = usize::try_from(word)
            .ok()
            .and_then(|offset| offset.checked_add(byte_count))
            .is_some_and(|end| end <= upload_byte_count);
        let aligned = word.is_multiple_of(alignment_byte_count as u64);
        (inside && aligned).then_some(UploadOffset(word as u32)).ok_or(self.bad_operand())
    }

    /// An operand that names a piece of the upload bytes that come with the list.
    pub(crate) fn upload_offset(&self, word: u64, upload_byte_count: usize) -> Result<UploadOffset, ListError> {
        let inside = usize::try_from(word).is_ok_and(|offset| offset < upload_byte_count);
        let aligned = word.is_multiple_of(UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT as u64);
        (inside && aligned).then_some(UploadOffset(word as u32)).ok_or(self.bad_operand())
    }
}

/// Splits a list into its commands, with the checks of the header and of the operand counts.
pub(crate) fn raw_commands(words: &[u64]) -> Result<Vec<RawCommand<'_>>, ListError> {
    let [mark, declared_word_count, command_words @ ..] = words else {
        return Err(ListError::NotAList);
    };
    if *mark != FORMAT_MARK {
        return Err(ListError::NotAList);
    }
    if *declared_word_count != words.len() as u64 {
        return Err(ListError::WordCountDiffers {
            declared: *declared_word_count,
            given: words.len(),
        });
    }
    let mut commands = Vec::new();
    let mut position = 0;
    while let Some(head) = command_words.get(position) {
        let word_index = HEADER_WORD_COUNT + position;
        let operand_count = (head >> OPERAND_COUNT_SHIFT) as usize;
        let operands = command_words
            .get(position + 1..position + 1 + operand_count)
            .ok_or(ListError::Truncated { word_index })?;
        commands.push(RawCommand {
            kind: head & KIND_MASK,
            operands,
            word_index,
        });
        position += 1 + operand_count;
    }
    Ok(commands)
}
