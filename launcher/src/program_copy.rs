//! The program that Wine starts: a copy of the game's executable that is loaded at the address
//! it was linked for.
//!
//! The game's executable says that it may lie anywhere, and Wine then puts it anywhere. The
//! copy differs from it in that one bit of its header. On APFS it takes no room of its own.
use object::LittleEndian;
use object::pe::{IMAGE_DLLCHARACTERISTICS_DYNAMIC_BASE, ImageDosHeader, ImageNtHeaders64, ImageOptionalHeader64};
use std::fs::File;
use std::io;
use std::mem::offset_of;
use std::os::unix::fs::FileExt;
use std::path::Path;

/// More than the headers of any program take.
const HEADERS: usize = 4 << 10;

#[derive(Debug, thiserror::Error)]
pub enum NoCopy {
    #[error("the file is no 64-bit Windows program")]
    NoProgram,
    #[error(transparent)]
    File(#[from] io::Error),
}

/// Where the flags of the program are in its file, and their value without the one bit.
fn flags_of_a_fixed_program(headers: &[u8]) -> Option<(u64, [u8; 2])> {
    let dos = ImageDosHeader::parse(headers).ok()?;
    let start = u64::from(dos.nt_headers_offset());
    let (nt, _) = <ImageNtHeaders64 as object::read::pe::ImageNtHeaders>::parse(headers, &mut { start }).ok()?;
    let flags = nt.optional_header.dll_characteristics.get(LittleEndian).0 & !IMAGE_DLLCHARACTERISTICS_DYNAMIC_BASE.0;
    let at = start as usize + offset_of!(ImageNtHeaders64, optional_header) + offset_of!(ImageOptionalHeader64, dll_characteristics);
    Some((at as u64, flags.to_le_bytes()))
}

pub fn make(original: &Path, copy: &Path) -> Result<(), NoCopy> {
    let mut headers = vec![0; HEADERS];
    File::open(original)?.read_exact_at(&mut headers, 0)?;
    let (at, flags) = flags_of_a_fixed_program(&headers).ok_or(NoCopy::NoProgram)?;
    if copy.exists() {
        std::fs::remove_file(copy)?;
    }
    std::fs::copy(original, copy)?;
    Ok(File::options().write(true).open(copy)?.write_all_at(&flags, at)?)
}
