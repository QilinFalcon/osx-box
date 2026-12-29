//! A PE image as the loader lays it out, read from its file or from memory.
//!
//! Everything is addressed by RVA (the distance from the start of the image), so the same
//! code serves the file on disk and the image mapped in the game's process. This module knows
//! the PE format and nothing about the game.

mod imports;
mod pointer_runs;

pub use pointer_runs::PointerRun;
use std::ops::Range;

/// Distance of an address from the start of the image.
pub type Rva = u32;

const DOS_HEADER_PE_OFFSET_FIELD: usize = 0x3c;
const PE_SIGNATURE: &[u8; 4] = b"PE\0\0";
const COFF_HEADER_BYTE_COUNT: usize = 20;
const COFF_SECTION_COUNT_FIELD: usize = 2;
const COFF_OPTIONAL_HEADER_SIZE_FIELD: usize = 16;
const OPTIONAL_HEADER_MAGIC_PE32_PLUS: u16 = 0x20b;
const OPTIONAL_HEADER_IMAGE_BASE_FIELD: usize = 24;
const OPTIONAL_HEADER_DATA_DIRECTORIES_FIELD: usize = 112;
const DATA_DIRECTORY_ENTRY_BYTE_COUNT: usize = 8;
const DATA_DIRECTORY_IMPORTS: usize = 1;
const DATA_DIRECTORY_EXCEPTION_TABLE: usize = 3;
const SECTION_HEADER_BYTE_COUNT: usize = 40;
const SECTION_NAME_BYTE_COUNT: usize = 8;
const SECTION_VIRTUAL_SIZE_FIELD: usize = 8;
const SECTION_RVA_FIELD: usize = 12;
const SECTION_RAW_SIZE_FIELD: usize = 16;
const SECTION_RAW_OFFSET_FIELD: usize = 20;
const SECTION_FLAGS_FIELD: usize = 36;
const SECTION_FLAG_EXECUTABLE: u32 = 0x2000_0000;
const SECTION_FLAG_WRITABLE: u32 = 0x8000_0000;
const RUNTIME_FUNCTION_BYTE_COUNT: usize = 12;
pub(crate) const POINTER_BYTE_COUNT: usize = 8;

#[derive(Debug, PartialEq, Eq)]
pub enum ImageError {
    /// The bytes end before a header or table that must be there.
    Truncated {
        what: &'static str,
    },
    NotPe32Plus,
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImageError::Truncated { what } => write!(formatter, "the image ends inside {what}"),
            ImageError::NotPe32Plus => write!(formatter, "not a 64-bit PE image"),
        }
    }
}

impl std::error::Error for ImageError {}

/// Where the bytes of a section are found in the buffer given to [`Image::parse`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// The file on disk: each section at its file offset.
    File,
    /// The mapped image: each section at its RVA.
    Memory,
}

pub struct Section<'bytes> {
    pub name: String,
    pub start: Rva,
    /// Where `bytes` starts in the buffer the image was parsed from.
    pub buffer_offset: usize,
    pub bytes: &'bytes [u8],
    pub executable: bool,
    pub writable: bool,
}

impl Section<'_> {
    fn offset_of(&self, rva: Rva) -> Option<usize> {
        let offset = rva.checked_sub(self.start)? as usize;
        (offset < self.bytes.len()).then_some(offset)
    }
}

/// Gives the memory of a mapped section (start, byte count), or nothing when it cannot be read.
pub type MappedSectionReader<'reader, 'bytes> = dyn FnMut(Rva, usize) -> Option<&'bytes [u8]> + 'reader;

enum SectionSource<'reader, 'bytes> {
    Buffer(Layout),
    Mapped(&'reader mut MappedSectionReader<'reader, 'bytes>),
}

struct SectionHeader {
    name: String,
    start: Rva,
    virtual_byte_count: usize,
    raw_byte_count: usize,
    raw_offset: usize,
    flags: u32,
}

/// One entry of the exception table: a piece of code the unwinder knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FunctionChunk {
    pub start: Rva,
    pub end: Rva,
}

pub struct Image<'bytes> {
    /// What must be subtracted from a stored pointer to get an RVA.
    pointer_base: u64,
    sections: Vec<Section<'bytes>>,
    unreadable_sections: Vec<String>,
    /// Where each section lies once loaded, with the part no file stores and with unreadable sections.
    declared_extents: Vec<std::ops::Range<Rva>>,
    /// Sorted by start.
    function_chunks: Vec<FunctionChunk>,
    /// Where the import directory starts, if the image has one (`imports`).
    import_directory: Option<Rva>,
}

fn read_u16(bytes: &[u8], offset: usize, what: &'static str) -> Result<u16, ImageError> {
    let field = bytes.get(offset..offset + 2).ok_or(ImageError::Truncated { what })?;
    Ok(u16::from_le_bytes([field[0], field[1]]))
}

fn read_u32(bytes: &[u8], offset: usize, what: &'static str) -> Result<u32, ImageError> {
    let field = bytes.get(offset..offset + 4).ok_or(ImageError::Truncated { what })?;
    Ok(u32::from_le_bytes([field[0], field[1], field[2], field[3]]))
}

fn read_u64(bytes: &[u8], offset: usize, what: &'static str) -> Result<u64, ImageError> {
    let low = read_u32(bytes, offset, what)?;
    let high = read_u32(bytes, offset + 4, what)?;
    Ok(u64::from(high) << 32 | u64::from(low))
}

impl<'bytes> Image<'bytes> {
    /// `bytes` starts at the DOS header. `loaded_at` is the address of that header when the
    /// image has been relocated (in memory); `None` keeps the base written in the header.
    pub fn parse(bytes: &'bytes [u8], layout: Layout, loaded_at: Option<u64>) -> Result<Self, ImageError> {
        Self::parse_from(bytes, SectionSource::Buffer(layout), loaded_at)
    }

    /// An image mapped in this process whose sections may not all be readable. `headers` is the
    /// readable start of the image; `read_section` gives a section's memory, or nothing when it
    /// cannot be read. Such sections are left out and named in [`Image::unreadable_sections`].
    pub fn parse_mapped(
        headers: &'bytes [u8],
        loaded_at: u64,
        read_section: &mut MappedSectionReader<'_, 'bytes>,
    ) -> Result<Self, ImageError> {
        Self::parse_from(headers, SectionSource::Mapped(read_section), Some(loaded_at))
    }

    fn parse_from(bytes: &'bytes [u8], mut source: SectionSource<'_, 'bytes>, loaded_at: Option<u64>) -> Result<Self, ImageError> {
        let pe_offset = read_u32(bytes, DOS_HEADER_PE_OFFSET_FIELD, "the DOS header")? as usize;
        if bytes.get(pe_offset..pe_offset + PE_SIGNATURE.len()) != Some(PE_SIGNATURE.as_slice()) {
            return Err(ImageError::NotPe32Plus);
        }
        let coff_header = pe_offset + PE_SIGNATURE.len();
        let optional_header = coff_header + COFF_HEADER_BYTE_COUNT;
        if read_u16(bytes, optional_header, "the optional header")? != OPTIONAL_HEADER_MAGIC_PE32_PLUS {
            return Err(ImageError::NotPe32Plus);
        }
        let section_count = read_u16(bytes, coff_header + COFF_SECTION_COUNT_FIELD, "the file header")? as usize;
        let optional_header_size = read_u16(bytes, coff_header + COFF_OPTIONAL_HEADER_SIZE_FIELD, "the file header")? as usize;
        let preferred_base = read_u64(bytes, optional_header + OPTIONAL_HEADER_IMAGE_BASE_FIELD, "the optional header")?;
        let section_table = optional_header + optional_header_size;
        let mut sections = Vec::new();
        let mut unreadable_sections = Vec::new();
        let mut declared_extents = Vec::new();
        for index in 0..section_count {
            let header = Self::parse_section_header(bytes, section_table + index * SECTION_HEADER_BYTE_COUNT)?;
            declared_extents.push(header.start..header.start.saturating_add(header.virtual_byte_count as Rva));
            let (buffer_offset, byte_count) = match source {
                SectionSource::Buffer(Layout::File) => (header.raw_offset, header.virtual_byte_count.min(header.raw_byte_count)),
                SectionSource::Buffer(Layout::Memory) | SectionSource::Mapped(_) => (header.start as usize, header.virtual_byte_count),
            };
            let section_bytes = match &mut source {
                SectionSource::Buffer(_) => Some(
                    bytes
                        .get(buffer_offset..buffer_offset + byte_count)
                        .ok_or(ImageError::Truncated { what: "a section" })?,
                ),
                SectionSource::Mapped(read_section) => read_section(header.start, byte_count),
            };
            match section_bytes {
                Some(section_bytes) => sections.push(Section {
                    name: header.name,
                    start: header.start,
                    buffer_offset,
                    bytes: section_bytes,
                    executable: header.flags & SECTION_FLAG_EXECUTABLE != 0,
                    writable: header.flags & SECTION_FLAG_WRITABLE != 0,
                }),
                None => unreadable_sections.push(header.name),
            }
        }
        let mut image = Image {
            pointer_base: loaded_at.unwrap_or(preferred_base),
            sections,
            unreadable_sections,
            declared_extents,
            function_chunks: Vec::new(),
            import_directory: None,
        };
        let data_directories = optional_header + OPTIONAL_HEADER_DATA_DIRECTORIES_FIELD;
        let import_directory = read_u32(
            bytes,
            data_directories + DATA_DIRECTORY_IMPORTS * DATA_DIRECTORY_ENTRY_BYTE_COUNT,
            "the data directories",
        )?;
        image.import_directory = (import_directory != 0).then_some(import_directory);

        let directory =
            optional_header + OPTIONAL_HEADER_DATA_DIRECTORIES_FIELD + DATA_DIRECTORY_EXCEPTION_TABLE * DATA_DIRECTORY_ENTRY_BYTE_COUNT;
        let table_start = read_u32(bytes, directory, "the data directories")?;
        let table_byte_count = read_u32(bytes, directory + 4, "the data directories")? as usize;
        let table = match table_byte_count {
            0 => &[],
            _ => image.read(table_start, table_byte_count).ok_or(ImageError::Truncated {
                what: "the exception table",
            })?,
        };
        image.function_chunks = table
            .as_chunks::<RUNTIME_FUNCTION_BYTE_COUNT>()
            .0
            .iter()
            .map(|entry| FunctionChunk {
                start: u32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]),
                end: u32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]]),
            })
            .filter(|chunk| chunk.start < chunk.end)
            .collect();
        image.function_chunks.sort_unstable();
        Ok(image)
    }

    fn parse_section_header(bytes: &[u8], header: usize) -> Result<SectionHeader, ImageError> {
        const WHAT: &str = "a section header";
        let name_bytes = bytes
            .get(header..header + SECTION_NAME_BYTE_COUNT)
            .ok_or(ImageError::Truncated { what: WHAT })?;
        Ok(SectionHeader {
            name: String::from_utf8_lossy(name_bytes).trim_end_matches('\0').to_string(),
            virtual_byte_count: read_u32(bytes, header + SECTION_VIRTUAL_SIZE_FIELD, WHAT)? as usize,
            start: read_u32(bytes, header + SECTION_RVA_FIELD, WHAT)?,
            raw_byte_count: read_u32(bytes, header + SECTION_RAW_SIZE_FIELD, WHAT)? as usize,
            raw_offset: read_u32(bytes, header + SECTION_RAW_OFFSET_FIELD, WHAT)? as usize,
            flags: read_u32(bytes, header + SECTION_FLAGS_FIELD, WHAT)?,
        })
    }

    /// Names of the sections a mapped image declares but whose memory could not be read.
    pub fn unreadable_sections(&self) -> &[String] {
        &self.unreadable_sections
    }

    pub fn sections(&self) -> &[Section<'bytes>] {
        &self.sections
    }

    pub fn function_chunks(&self) -> &[FunctionChunk] {
        &self.function_chunks
    }

    /// Whether a loaded image has `rva` inside one of its sections, stored in the file or not.
    pub fn declares(&self, rva: Rva) -> bool {
        self.declared_extents.iter().any(|extent| extent.contains(&rva))
    }

    /// How many bytes the loaded image takes, with the parts no file stores.
    pub fn loaded_byte_count(&self) -> usize {
        self.declared_extents.iter().map(|extent| extent.end as usize).max().unwrap_or(0)
    }

    pub fn section_containing(&self, rva: Rva) -> Option<&Section<'bytes>> {
        self.sections.iter().find(|section| section.offset_of(rva).is_some())
    }

    /// The bytes from `rva` to the end of its section, at most `byte_count` of them.
    pub fn read_up_to(&self, rva: Rva, byte_count: usize) -> Option<&'bytes [u8]> {
        let section = self.section_containing(rva)?;
        let offset = section.offset_of(rva)?;
        let end = section.bytes.len().min(offset.saturating_add(byte_count));
        Some(&section.bytes[offset..end])
    }

    /// Exactly `byte_count` bytes at `rva`, or nothing.
    pub fn read(&self, rva: Rva, byte_count: usize) -> Option<&'bytes [u8]> {
        self.read_up_to(rva, byte_count).filter(|bytes| bytes.len() == byte_count)
    }

    /// Where the byte at `rva` is in the buffer the image was parsed from.
    pub fn buffer_offset_of(&self, rva: Rva) -> Option<usize> {
        let section = self.section_containing(rva)?;
        Some(section.buffer_offset + section.offset_of(rva)?)
    }

    pub fn is_code(&self, rva: Rva) -> bool {
        self.section_containing(rva).is_some_and(|section| section.executable)
    }

    /// The RVA a stored 64-bit pointer value refers to, if it points into the image.
    pub fn rva_of_pointer_value(&self, value: u64) -> Option<Rva> {
        let rva = Rva::try_from(value.checked_sub(self.pointer_base)?).ok()?;
        self.section_containing(rva).map(|_| rva)
    }

    /// The pointer stored at `rva`, as an RVA.
    pub fn read_pointer(&self, rva: Rva) -> Option<Rva> {
        let bytes = self.read(rva, POINTER_BYTE_COUNT)?;
        self.rva_of_pointer_value(u64::from_le_bytes(bytes.try_into().ok()?))
    }

    /// The address in the running process of an RVA. Only meaningful for an image in memory.
    pub fn address_of(&self, rva: Rva) -> u64 {
        self.pointer_base + u64::from(rva)
    }

    /// The chunk that starts exactly at `rva`.
    pub fn function_chunk_starting_at(&self, rva: Rva) -> Option<Range<Rva>> {
        let index = self.function_chunks.binary_search_by_key(&rva, |chunk| chunk.start).ok()?;
        Some(self.function_chunks[index].start..self.function_chunks[index].end)
    }

    /// Where the first chunk after `rva` starts.
    pub fn next_function_chunk_start(&self, rva: Rva) -> Option<Rva> {
        let index = self.function_chunks.partition_point(|chunk| chunk.start <= rva);
        self.function_chunks.get(index).map(|chunk| chunk.start)
    }
}

#[cfg(test)]
pub(crate) mod test_image;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_and_memory_layouts_read_the_same_bytes() {
        let built = test_image::TestImageBuilder::new()
            .code(&[0x90, 0xc3])
            .read_only_data(&[1, 2, 3, 4, 5, 6, 7, 8])
            .build();
        let from_file = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
        let from_memory = Image::parse(&built.memory_bytes, Layout::Memory, None).unwrap();
        for image in [&from_file, &from_memory] {
            assert_eq!(image.read(built.code_start, 2), Some([0x90, 0xc3].as_slice()));
            assert_eq!(image.read(built.read_only_data_start, 8), Some([1, 2, 3, 4, 5, 6, 7, 8].as_slice()));
            assert!(image.is_code(built.code_start));
            assert!(!image.is_code(built.read_only_data_start));
        }
    }

    #[test]
    fn a_read_past_the_end_of_a_section_gives_nothing() {
        let built = test_image::TestImageBuilder::new().code(&[0xc3]).build();
        let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
        assert_eq!(image.read(built.code_start, 2), None);
        assert_eq!(image.read_up_to(built.code_start, 2), Some([0xc3].as_slice()));
    }

    #[test]
    fn pointers_follow_the_place_the_image_was_loaded_at() {
        let built = test_image::TestImageBuilder::new().code(&[0xc3]).build();
        let loaded_at = 0x7ff6_0000_0000;
        let image = Image::parse(&built.memory_bytes, Layout::Memory, Some(loaded_at)).unwrap();
        assert_eq!(
            image.rva_of_pointer_value(loaded_at + u64::from(built.code_start)),
            Some(built.code_start)
        );
        assert_eq!(
            image.rva_of_pointer_value(test_image::PREFERRED_BASE + u64::from(built.code_start)),
            None
        );
    }

    #[test]
    fn function_chunks_are_found_by_start() {
        let built = test_image::TestImageBuilder::new()
            .code(&[0x90; 32])
            .function_chunk(0, 8)
            .function_chunk(16, 32)
            .build();
        let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
        let first = built.code_start;
        assert_eq!(image.function_chunk_starting_at(first), Some(first..first + 8));
        assert_eq!(image.function_chunk_starting_at(first + 1), None);
        assert_eq!(image.next_function_chunk_start(first), Some(first + 16));
    }

    #[test]
    fn a_mapped_image_is_read_without_its_unreadable_sections() {
        let built = test_image::TestImageBuilder::new()
            .code(&[0x90, 0xc3])
            .read_only_data(&[1; 8])
            .build();
        let memory = &built.memory_bytes;
        let mut read_section = |start: Rva, byte_count: usize| {
            let readable = start != built.read_only_data_start;
            readable.then(|| &memory[start as usize..start as usize + byte_count])
        };
        let image = Image::parse_mapped(&memory[..0x400], test_image::PREFERRED_BASE, &mut read_section).unwrap();
        assert_eq!(image.read(built.code_start, 2), Some([0x90, 0xc3].as_slice()));
        assert_eq!(image.read(built.read_only_data_start, 8), None);
        assert_eq!(image.unreadable_sections(), [".rdata".to_string()]);
    }

    #[test]
    fn something_that_is_not_a_pe_file_is_refused() {
        assert_eq!(Image::parse(&[0u8; 256], Layout::File, None).err(), Some(ImageError::NotPe32Plus));
        assert_eq!(
            Image::parse(&[0u8; 8], Layout::File, None).err(),
            Some(ImageError::Truncated { what: "the DOS header" })
        );
    }
}
