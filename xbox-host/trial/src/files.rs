//! The reads as the game makes them: a file, a queue, a status behind the reads.
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::time::{Duration, Instant};

type Object = *mut *const usize;
type Method = unsafe extern "system" fn(Object, usize, usize, usize, usize) -> i32;

#[link(name = "XCRDAPI", kind = "raw-dylib")]
unsafe extern "system" {
    fn DStorageGetFactory(name: *const c_void, factory: *mut Object) -> i32;
}

#[link(name = "xmem", kind = "raw-dylib")]
unsafe extern "system" {
    fn XMemAllocatePhysicalPages(kind: u32, count: *mut usize, pages: *mut u64) -> i32;
    fn XMemFreePhysicalPages(count: usize, pages: *const u64) -> i32;
    fn XMemVirtualAlloc(address: *const c_void, byte_count: usize, kind: u32, attributes: u64, protection: u32) -> *mut u8;
    fn XMemMapPhysicalPages(address: *mut u8, count: usize, pages: *const u64) -> *mut u8;
}

const DEFLATED: u64 = 1;
const TO_PHYSICAL_PAGES: u64 = 1 << 21;
const PAGE: usize = 65_536;

/// # Safety
/// The words are what the method at this offset takes.
unsafe fn call(object: Object, offset: usize, words: [usize; 4]) -> i32 {
    let [a, b, c, d] = words;
    // SAFETY: as the caller says; more words than a method takes do no harm.
    unsafe {
        let method: Method = std::mem::transmute((*object).byte_add(offset).read());
        method(object, a, b, c, d)
    }
}

/// A zlib stream of one block that is stored as it is.
fn as_a_zlib_stream(text: &[u8]) -> Vec<u8> {
    let count = u16::try_from(text.len()).expect("one block holds less than 64 KiB");
    [&[0x78, 0x01, 0x01][..], &count.to_le_bytes(), &(!count).to_le_bytes(), text].concat()
}

struct Reads {
    queue: Object,
    statuses: Object,
    file: Object,
}

impl Reads {
    fn open(path: &std::path::Path) -> Option<Self> {
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let [mut factory, mut queue, mut statuses, mut file] = [std::ptr::null_mut::<*const usize>(); 4];
        let description = [0_usize; 4];
        // SAFETY: the calls of the game's own start, with variables that outlive them.
        unsafe {
            let is_made = DStorageGetFactory(std::ptr::null(), &mut factory) == 0
                && call(factory, 0x40, [0x200_0000, 0, 0, 0]) >= 0
                && call(factory, 0x20, [path.as_ptr().addr(), 0, (&raw mut file).addr(), 0]) == 0
                && call(factory, 0x28, [1, 0, 0, (&raw mut statuses).addr()]) == 0
                && call(factory, 0x50, [description.as_ptr().addr(), 0, (&raw mut queue).addr(), 0]) == 0;
            is_made.then_some(Self { queue, statuses, file })
        }
    }

    /// The record of the console's request.
    fn read(&self, options: u64, target: usize, offset_in_page: u64, byte_count: usize, from: usize, packed_byte_count: usize) {
        let record =
            [options, target as u64, offset_in_page, byte_count as u64, self.file.addr() as u64, from as u64, packed_byte_count as u64, 0];
        // SAFETY: the record as the game writes it.
        unsafe { call(self.queue, 0x18, [record.as_ptr().addr(), 0, 0, 0]) };
    }

    fn are_done_soon(&self) -> bool {
        // SAFETY: a status behind the reads, submitted and asked for until it is there.
        unsafe {
            call(self.queue, 0x20, [self.statuses.addr(), 0, 0, 0]);
            call(self.queue, 0x30, [0; 4]);
            let begun = Instant::now();
            while call(self.statuses, 0x18, [0; 4]) as u8 == 0 {
                if begun.elapsed() > Duration::from_secs(5) {
                    return false;
                }
                std::thread::yield_now();
            }
            call(self.statuses, 0x20, [0; 4]) == 0
        }
    }
}

fn pieces_are_read(reads: &Reads, text: &[u8], packed_byte_count: usize) -> bool {
    let (mut plain, mut unpacked) = (vec![0_u8; text.len()], vec![0_u8; text.len()]);
    reads.read(0, plain.as_mut_ptr().addr(), 0, text.len(), packed_byte_count, text.len());
    reads.read(DEFLATED, unpacked.as_mut_ptr().addr(), 0, text.len(), 0, packed_byte_count);
    reads.are_done_soon() && plain == text && unpacked == text
}

/// Over the border of two pages, neither of them mapped until the bytes are there. Which pages
/// they are the game says after the read is in the queue.
fn physical_pages_are_written(reads: &Reads, text: &[u8], packed_byte_count: usize) -> bool {
    const RESERVE: u32 = 0x2000;
    const READ_AND_WRITE: u32 = 4;
    let offset = PAGE - 100;
    let (mut words, mut count) = ([0_u64; 2], 2_usize);
    // SAFETY: the calls of the game, with the place reserved for two pages.
    unsafe {
        if XMemAllocatePhysicalPages(0, &mut count, words.as_mut_ptr()) == 0 {
            return false;
        }
        let pages = [words[1], words[0]];
        let words = std::cell::UnsafeCell::new([0_u64; 2]);
        let options = DEFLATED | TO_PHYSICAL_PAGES;
        reads.read(options, words.get().addr(), offset as u64, text.len(), 0, packed_byte_count);
        words.get().write_volatile(pages);
        let are_done = reads.are_done_soon();
        let view = XMemVirtualAlloc(std::ptr::null(), 2 * PAGE, RESERVE, 0, READ_AND_WRITE);
        let is_there =
            !XMemMapPhysicalPages(view, 2, pages.as_ptr()).is_null() && std::slice::from_raw_parts(view.add(offset), text.len()) == text;
        XMemMapPhysicalPages(view, 2, std::ptr::null());
        XMemFreePhysicalPages(2, pages.as_ptr());
        are_done && is_there
    }
}

/// The drives by which the console knows the installed game and its room for what may be lost.
fn drives_are_there() -> [bool; 2] {
    let program = std::env::args_os().next().map(std::path::PathBuf::from);
    let name = program.as_deref().and_then(|program| program.file_name()).unwrap_or_default().to_owned();
    let is_there = std::path::Path::new("G:/").join(&name).metadata().is_ok_and(|file| file.is_file());
    let is_refused = std::fs::write("G:/a new file", "").is_err();
    let is_kept = std::fs::write("T:/trial.txt", "1").is_ok() && std::fs::read("T:/trial.txt").is_ok_and(|text| text == b"1");
    [is_there && is_refused, is_kept]
}

/// By Windows' functions, as the game reads its archives and unpacks them itself.
fn is_read_past_the_queue(path: &std::path::Path, whole: &[u8]) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, OPEN_EXISTING, ReadFile};
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let (mut first, mut second, mut counts) = ([0_u8; 100], [0_u8; 100], [0_u32; 2]);
    // SAFETY: a file of the trial's own, read in two steps.
    unsafe {
        let nothing = std::ptr::null_mut();
        let file = CreateFileW(path.as_ptr(), GENERIC_READ, FILE_SHARE_READ, std::ptr::null(), OPEN_EXISTING, 0, nothing);
        let is_read = file != INVALID_HANDLE_VALUE
            && ReadFile(file, first.as_mut_ptr(), 100, &mut counts[0], std::ptr::null_mut()) != 0
            && ReadFile(file, second.as_mut_ptr(), 100, &mut counts[1], std::ptr::null_mut()) != 0;
        CloseHandle(file);
        is_read && counts == [100, 100] && first == whole[..100] && second == whole[100..200]
    }
}

/// Whether no block read from all over the archive is empty.
pub fn holes_are_filled(archive: &str) -> std::io::Result<bool> {
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, OPEN_EXISTING, ReadFile};
    use windows_sys::Win32::System::IO::{OVERLAPPED, OVERLAPPED_0, OVERLAPPED_0_0};
    let byte_count = std::fs::metadata(archive)?.len();
    let path: Vec<u16> = archive.encode_utf16().chain([0]).collect();
    let mut bytes = vec![0_u8; 256 << 10];
    let mut empty = 0;
    // SAFETY: reads at chosen places, as the game makes them.
    unsafe {
        let nothing = std::ptr::null_mut();
        let file = CreateFileW(path.as_ptr(), GENERIC_READ, FILE_SHARE_READ, std::ptr::null(), OPEN_EXISTING, 0, nothing);
        if file == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        for part in 1..40 {
            let offset = byte_count / 40 * part;
            let halves = OVERLAPPED_0_0 { Offset: offset as u32, OffsetHigh: (offset >> 32) as u32 };
            let mut place = OVERLAPPED { Anonymous: OVERLAPPED_0 { Anonymous: halves }, ..Default::default() };
            let mut count = 0;
            if ReadFile(file, bytes.as_mut_ptr(), bytes.len() as u32, &mut count, &mut place) == 0 || count as usize != bytes.len() {
                return Err(std::io::Error::last_os_error());
            }
            empty += bytes.chunks(4096).filter(|block| block.iter().all(|byte| *byte == 0)).count();
        }
        CloseHandle(file);
    }
    println!("     {empty} empty blocks of {}", 39 * bytes.len() / 4096);
    Ok(empty == 0)
}

pub fn checks() -> [(&'static str, bool); 5] {
    let text: Vec<u8> = (0..50_000_u32).map(|number| (number / 3) as u8).collect();
    let packed = as_a_zlib_stream(&text);
    let path = std::env::temp_dir().join("trial-reads.bin");
    let reads = std::fs::write(&path, [&packed[..], &text].concat()).ok().and_then(|()| Reads::open(&path));
    let reads = reads.as_ref();
    let [game_is_there, room_is_there] = drives_are_there();
    [
        ("the installed game is drive G:, and nothing is written there", game_is_there),
        ("drive T: keeps what is written", room_is_there),
        ("a file is read past the queue", is_read_past_the_queue(&path, &[&packed[..], &text].concat())),
        ("a plain and a packed piece are read, then the status", reads.is_some_and(|reads| pieces_are_read(reads, &text, packed.len()))),
        ("a piece is read into physical pages", reads.is_some_and(|reads| physical_pages_are_written(reads, &text, packed.len()))),
    ]
}
