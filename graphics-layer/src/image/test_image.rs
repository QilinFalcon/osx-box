//! Builds small PE images for tests, in both layouts.
use super::Rva;

pub const PREFERRED_BASE: u64 = 0x1_4000_0000;
const SECTION_ALIGNMENT: u32 = 0x1000;
const HEADER_BYTE_COUNT: usize = 0x400;
const PE_OFFSET: usize = 0x80;
const OPTIONAL_HEADER_BYTE_COUNT: usize = 240;

pub struct BuiltImage {
    pub file_bytes: Vec<u8>,
    pub memory_bytes: Vec<u8>,
    pub code_start: Rva,
    pub read_only_data_start: Rva,
}

#[derive(Default)]
pub struct TestImageBuilder {
    code: Vec<u8>,
    read_only_data: Vec<u8>,
    /// Offsets inside the code section.
    function_chunks: Vec<(u32, u32)>,
    /// Where the headers say the import directory is, from the start of the read-only data.
    import_directory_in_read_only_data: Option<Rva>,
}

fn aligned(byte_count: usize) -> u32 {
    (byte_count as u32).div_ceil(SECTION_ALIGNMENT).max(1) * SECTION_ALIGNMENT
}

impl TestImageBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn code(mut self, bytes: &[u8]) -> Self {
        self.code = bytes.to_vec();
        self
    }

    pub fn read_only_data(mut self, bytes: &[u8]) -> Self {
        self.read_only_data = bytes.to_vec();
        self
    }

    pub fn function_chunk(mut self, start_in_code: u32, end_in_code: u32) -> Self {
        self.function_chunks.push((start_in_code, end_in_code));
        self
    }

    /// The read-only data starts with an import directory.
    pub fn import_directory_at_the_start_of_read_only_data(mut self) -> Self {
        self.import_directory_in_read_only_data = Some(0);
        self
    }

    /// As a loader leaves the headers that binds the imports itself and shows the system an
    /// empty directory: they say the descriptor that ends the directory at the start of the
    /// read-only data.
    pub fn import_directory_moved_behind_its_modules(mut self, module_count: Rva) -> Self {
        self.import_directory_in_read_only_data = Some(module_count * 20);
        self
    }

    pub fn code_start(&self) -> Rva {
        SECTION_ALIGNMENT
    }

    pub fn read_only_data_start(&self) -> Rva {
        self.code_start() + aligned(self.code.len())
    }

    pub fn build(self) -> BuiltImage {
        let code_start = self.code_start();
        let read_only_data_start = self.read_only_data_start();
        let exception_table_start = read_only_data_start + aligned(self.read_only_data.len());
        let exception_table: Vec<u8> = self
            .function_chunks
            .iter()
            .flat_map(|(start, end)| [code_start + start, code_start + end, 0])
            .flat_map(u32::to_le_bytes)
            .collect();
        let sections: [(&[u8; 8], Rva, &[u8], u32); 3] = [
            (b".text\0\0\0", code_start, &self.code, 0x6000_0020),
            (b".rdata\0\0", read_only_data_start, &self.read_only_data, 0x4000_0040),
            (b".pdata\0\0", exception_table_start, &exception_table, 0x4000_0040),
        ];

        let mut header = vec![0u8; HEADER_BYTE_COUNT];
        header[0x3c..0x40].copy_from_slice(&(PE_OFFSET as u32).to_le_bytes());
        header[PE_OFFSET..PE_OFFSET + 4].copy_from_slice(b"PE\0\0");
        let coff_header = PE_OFFSET + 4;
        header[coff_header + 2..coff_header + 4].copy_from_slice(&(sections.len() as u16).to_le_bytes());
        header[coff_header + 16..coff_header + 18].copy_from_slice(&(OPTIONAL_HEADER_BYTE_COUNT as u16).to_le_bytes());
        let optional_header = coff_header + 20;
        header[optional_header..optional_header + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        header[optional_header + 24..optional_header + 32].copy_from_slice(&PREFERRED_BASE.to_le_bytes());
        if let Some(within) = self.import_directory_in_read_only_data {
            let import_directory = optional_header + 112 + 8;
            header[import_directory..import_directory + 4].copy_from_slice(&(read_only_data_start + within).to_le_bytes());
        }
        let exception_directory = optional_header + 112 + 3 * 8;
        header[exception_directory..exception_directory + 4].copy_from_slice(&exception_table_start.to_le_bytes());
        header[exception_directory + 4..exception_directory + 8].copy_from_slice(&(exception_table.len() as u32).to_le_bytes());

        let mut file_bytes = header;
        let mut raw_offset = HEADER_BYTE_COUNT;
        let section_table = optional_header + OPTIONAL_HEADER_BYTE_COUNT;
        let image_byte_count = (exception_table_start + aligned(exception_table.len())) as usize;
        let mut memory_bytes = vec![0u8; image_byte_count];
        for (index, (name, start, bytes, flags)) in sections.iter().enumerate() {
            let section_header = section_table + index * 40;
            file_bytes[section_header..section_header + 8].copy_from_slice(*name);
            let fields = [bytes.len() as u32, *start, bytes.len() as u32, raw_offset as u32];
            for (field_index, field) in fields.iter().enumerate() {
                let at = section_header + 8 + 4 * field_index;
                file_bytes[at..at + 4].copy_from_slice(&field.to_le_bytes());
            }
            file_bytes[section_header + 36..section_header + 40].copy_from_slice(&flags.to_le_bytes());
            file_bytes.extend_from_slice(bytes);
            raw_offset += bytes.len();
            memory_bytes[*start as usize..*start as usize + bytes.len()].copy_from_slice(bytes);
        }
        memory_bytes[..HEADER_BYTE_COUNT].copy_from_slice(&file_bytes[..HEADER_BYTE_COUNT]);
        BuiltImage {
            file_bytes,
            memory_bytes,
            code_start,
            read_only_data_start,
        }
    }
}

/// Read-only data with an import directory at its start: two modules, the first importing
/// `first_names` and the second `second_names` (nothing for a name: by number).
pub fn imports(start: Rva, first_names: &[Option<&str>], second_names: &[Option<&str>]) -> (Vec<u8>, [Rva; 2]) {
    let modules = [first_names, second_names];
    let directory_byte_count = 3 * 20;
    let mut data = vec![0u8; directory_byte_count];
    let mut slot_tables = [0; 2];
    for (module, names) in modules.into_iter().enumerate() {
        let module_name = start + data.len() as Rva;
        data.extend_from_slice(b"module.dll\0\0");
        let mut entries = Vec::new();
        for name in names {
            entries.push(match name {
                Some(name) => {
                    let hint_and_name = u64::from(start) + data.len() as u64;
                    data.extend_from_slice(&[0, 0]);
                    data.extend_from_slice(name.as_bytes());
                    data.push(0);
                    hint_and_name
                }
                None => 1 << 63 | 7,
            });
        }
        entries.push(0);
        data.resize(data.len().next_multiple_of(8), 0);
        let names_table = start + data.len() as Rva;
        data.extend(entries.iter().flat_map(|entry| entry.to_le_bytes()));
        // As loaded: the slots hold addresses, which say nothing of the names.
        slot_tables[module] = start + data.len() as Rva;
        data.extend(entries.iter().flat_map(|_| 0x7fff_0000_1000u64.to_le_bytes()));
        let descriptor = module * 20;
        data[descriptor..descriptor + 4].copy_from_slice(&names_table.to_le_bytes());
        data[descriptor + 12..descriptor + 16].copy_from_slice(&module_name.to_le_bytes());
        data[descriptor + 16..descriptor + 20].copy_from_slice(&slot_tables[module].to_le_bytes());
    }
    (data, slot_tables)
}
