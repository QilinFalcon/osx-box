//! Reads a PE image mapped in this process from its headers, without knowing its name or size.
use crate::image::Image;

const MEM_COMMIT: u32 = 0x1000;
const PAGE_NOACCESS: u32 = 0x01;
const PAGE_GUARD: u32 = 0x100;
const DOS_SIGNATURE: [u8; 2] = *b"MZ";
const PAGE_BYTE_COUNT: usize = 0x1000;
const CURRENT_PROCESS: isize = -1;

#[repr(C)]
#[derive(Default)]
struct MemoryBasicInformation {
    base_address: usize,
    allocation_base: usize,
    allocation_protect: u32,
    partition_id: u32,
    region_byte_count: usize,
    state: u32,
    protect: u32,
    kind: u32,
    padding: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualQuery(address: usize, information: *mut MemoryBasicInformation, byte_count: usize) -> usize;
    fn ReadProcessMemory(process: isize, address: usize, buffer: *mut u8, byte_count: usize, read_byte_count: *mut usize) -> i32;
}

fn query(address: usize) -> Option<MemoryBasicInformation> {
    let mut information = MemoryBasicInformation::default();
    // SAFETY: VirtualQuery only writes the structure given to it.
    let written = unsafe { VirtualQuery(address, &mut information, size_of::<MemoryBasicInformation>()) };
    (written != 0).then_some(information)
}

fn is_readable(information: &MemoryBasicInformation) -> bool {
    information.state == MEM_COMMIT && information.protect & (PAGE_NOACCESS | PAGE_GUARD) == 0 && information.protect != 0
}

/// Whether the page at `address` can really be read. The system's own copy routine reports an
/// unreadable page as an error where a plain read would fault; under this loader some regions
/// are listed as committed and readable although nothing is mapped there.
fn page_can_be_read(address: usize) -> bool {
    let mut byte = 0u8;
    let mut read_byte_count = 0;
    // SAFETY: the routine writes one byte into `byte` or fails; it never faults in this process.
    unsafe { ReadProcessMemory(CURRENT_PROCESS, address, &mut byte, 1, &mut read_byte_count) != 0 && read_byte_count == 1 }
}

/// Whether every byte of `start..start + byte_count` can be read.
pub(super) fn range_is_readable(start: usize, byte_count: usize) -> bool {
    let end = start + byte_count;
    let mut address = start;
    while address < end {
        let Some(information) = query(address).filter(is_readable) else {
            return false;
        };
        let region_end = (information.base_address + information.region_byte_count).min(end);
        if !(address..region_end).step_by(PAGE_BYTE_COUNT).all(page_can_be_read) {
            return false;
        }
        address = information.base_address + information.region_byte_count;
    }
    true
}

/// The readable start of the allocation at `base`, if it begins like an executable image.
fn image_headers(base: usize) -> Option<&'static [u8]> {
    let header_byte_count = query(base)?.region_byte_count.min(PAGE_BYTE_COUNT);
    if !range_is_readable(base, header_byte_count) {
        return None;
    }
    // SAFETY: the range was just read without a fault; a loaded image stays mapped for the life of the process.
    let headers: &'static [u8] = unsafe { std::slice::from_raw_parts(base as *const u8, header_byte_count) };
    (headers.get(..DOS_SIGNATURE.len())? == DOS_SIGNATURE).then_some(headers)
}

/// A mapped image, with the sections that could be read.
pub(super) struct MappedImage {
    pub base: usize,
    pub image: Image<'static>,
}

fn readable_section(base: usize, start: u32, byte_count: usize) -> Option<&'static [u8]> {
    let address = base + start as usize;
    // SAFETY: only made when the whole range was read without a fault; a loaded image stays mapped.
    range_is_readable(address, byte_count).then(|| unsafe { std::slice::from_raw_parts(address as *const u8, byte_count) })
}

/// The image whose headers are at `base`, with the sections that can be read.
pub(super) fn mapped_image_at(base: usize) -> Option<MappedImage> {
    let headers = image_headers(base)?;
    let mut read_section = |start: u32, byte_count: usize| readable_section(base, start, byte_count);
    let image = Image::parse_mapped(headers, base as u64, &mut read_section).ok()?;
    Some(MappedImage { base, image })
}
