//! The calls of `xmem`, with the numbers the game gives.
use std::ffi::c_void;
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Memory::VirtualFree;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

#[link(name = "xmem", kind = "raw-dylib")]
unsafe extern "system" {
    fn XMemAlloc(byte_count: usize, attributes: u64) -> *mut c_void;
    fn XMemFree(memory: *mut c_void, attributes: u64);
    fn XMemVirtualAlloc(address: *const c_void, byte_count: usize, kind: u32, attributes: u64, protection: u32) -> *mut u8;
    fn XMemAllocatePhysicalPages(kind: u32, count: *mut usize, pages: *mut u64) -> i32;
    fn XMemFreePhysicalPages(count: usize, pages: *const u64) -> i32;
    fn XMemMapPhysicalPages(address: *mut u8, count: usize, pages: *const u64) -> *mut u8;
    fn XMemMapPhysicalPagesScatter(addresses: *const *mut u8, count: usize, pages: *const u64) -> i32;
}

const PAGE: usize = 64 << 10;
const RESERVE: u32 = 0x2040_2000;
const RESERVE_AND_COMMIT: u32 = 0x2040_3000;
const REPLACE: u32 = 0x2040_6000;
const PLACEHOLDER: u32 = 0x4_2000;
const NO_ACCESS: u32 = 0x1;
const GRAPHICS_MEMORY: u32 = 0x2004;
const RELEASE: u32 = 0x8000;
const RELEASE_AND_KEEP_THE_PLACE: u32 = 0x8002;
const SOUND_MEMORY: u64 = 0xF081_4000;

fn can_be_read(at: *const u8) -> bool {
    let mut byte = 0u8;
    // SAFETY: the call checks the address itself.
    unsafe { ReadProcessMemory(GetCurrentProcess(), at.cast(), (&raw mut byte).cast(), 1, std::ptr::null_mut()) != 0 }
}

/// # Safety
/// The byte can be read and written.
unsafe fn holds_a_byte(at: *mut u8, byte: u8) -> bool {
    // SAFETY: as the caller says.
    unsafe {
        at.write_volatile(byte);
        at.read_volatile() == byte
    }
}

type Check = (&'static str, bool);

/// # Safety
/// All of it is memory taken here.
unsafe fn plain(checks: &mut Vec<Check>) {
    // SAFETY: as above.
    unsafe {
        let at = XMemVirtualAlloc(std::ptr::null(), 3 * PAGE, RESERVE_AND_COMMIT, 0, GRAPHICS_MEMORY);
        checks.push(("graphics memory lies on a page of 64 KiB", !at.is_null() && at as usize % PAGE == 0));
        const LOW_ADDRESS: u64 = 1 << 2;
        let low = XMemVirtualAlloc(std::ptr::null(), 3 * PAGE, RESERVE_AND_COMMIT, LOW_ADDRESS, GRAPHICS_MEMORY);
        let is_low = |address: *mut u8| (address as usize) < 1 << 32;
        checks.push((
            "memory lies under 4 GiB where the game asks for it, and above otherwise",
            !low.is_null() && is_low(low) && !is_low(at),
        ));
        VirtualFree(low.cast(), 0, RELEASE);
        checks.push(("its last byte can be used", holds_a_byte(at.add(3 * PAGE - 1), 7)));
        checks.push(("it is given back", VirtualFree(at.cast(), 0, RELEASE) != 0 && !can_be_read(at)));

        let place = XMemVirtualAlloc(std::ptr::null(), 4 * PAGE, PLACEHOLDER, 0, NO_ACCESS);
        let is_split = VirtualFree(place.cast(), PAGE, RELEASE_AND_KEEP_THE_PLACE) != 0;
        let first = XMemVirtualAlloc(place.cast(), PAGE, REPLACE, 0, GRAPHICS_MEMORY);
        let second = XMemVirtualAlloc(place.add(PAGE).cast(), 3 * PAGE, REPLACE, 0, GRAPHICS_MEMORY);
        checks.push(("a reserved place is split and each part taken", is_split && first == place && second == place.add(PAGE)));

        let sound = XMemAlloc(100, SOUND_MEMORY);
        checks.push(("memory for sound lies on a page of 64 KiB", !sound.is_null() && sound as usize % PAGE == 0));
        XMemFree(sound, SOUND_MEMORY);
        let small = XMemAlloc(100, 0);
        checks.push(("small memory comes from the heap", holds_a_byte(small.cast(), 1)));
        XMemFree(small, 0);
    }
}

/// # Safety
/// As above.
unsafe fn physical(checks: &mut Vec<Check>) {
    // SAFETY: as above.
    unsafe {
        let (mut count, mut pages) = (4, [0u64; 4]);
        checks.push(("physical pages are given", XMemAllocatePhysicalPages(0x380, &mut count, pages.as_mut_ptr()) != 0));
        let first = XMemVirtualAlloc(std::ptr::null(), 4 * PAGE, RESERVE, 0, GRAPHICS_MEMORY);
        let second = XMemVirtualAlloc(std::ptr::null(), 4 * PAGE, RESERVE, 0, GRAPHICS_MEMORY);
        checks.push(("addresses without pages are zeros", first.read_volatile() == 0));
        let part = XMemVirtualAlloc(second.add(PAGE).cast(), PAGE, REPLACE, 0, GRAPHICS_MEMORY);
        checks.push(("a part of them is reserved again where it is", part == second.add(PAGE)));
        checks.push(("the pages are mapped", XMemMapPhysicalPages(first, 4, pages.as_ptr()) == first));
        let backwards = [second.add(2 * PAGE), second.add(PAGE), second];
        checks.push(("and once more, scattered", XMemMapPhysicalPagesScatter(backwards.as_ptr(), 3, pages.as_ptr()) != 0));
        let is_the_same = holds_a_byte(first.add(5), 42) && second.add(2 * PAGE + 5).read_volatile() == 42;
        checks.push(("a write at one address is read at the other", is_the_same));
        let is_hidden = !XMemMapPhysicalPages(first, 4, std::ptr::null()).is_null() && first.add(5).read_volatile() == 0;
        checks.push(("pages are taken from an address", is_hidden));
        let (places, of_the_pool) = ([second.add(3 * PAGE), second, second.add(PAGE)], [pages[3], 0, pages[1]]);
        let is_mixed = XMemMapPhysicalPagesScatter(places.as_ptr(), 3, of_the_pool.as_ptr()) != 0
            && second.add(2 * PAGE + 5).read_volatile() == 42
            && places[1].add(5).read_volatile() == 0;
        checks.push(("one call maps pages and empties an address", is_mixed));
        checks.push(("and stay at the other", second.add(2 * PAGE + 5).read_volatile() == 42));
        checks.push((
            "the address shows pages again",
            XMemMapPhysicalPages(first, 1, &pages[0]) == first && first.add(5).read_volatile() == 42,
        ));
        checks.push(("addresses with pages are given back", VirtualFree(first.cast(), 0, RELEASE) != 0 && !can_be_read(first)));
        checks.push((
            "freed pages stay where they are shown",
            XMemFreePhysicalPages(4, pages.as_ptr()) != 0 && second.add(2 * PAGE + 5).read_volatile() == 42,
        ));
        checks.push(("a page that was freed is refused", XMemMapPhysicalPages(second, 1, pages.as_ptr()).is_null()));
    }
}

/// What the game does first with physical pages, with its own numbers: a low place is reserved
/// and split, and pages are mapped into one part of it.
///
/// # Safety
/// As above.
unsafe fn as_the_game_begins(checks: &mut Vec<Check>) {
    const LOW_MEMORY: u64 = 7;
    const PARTS: [usize; 5] = [0xa0_0000, 0x10_0000, 0x1b0_0000, 0x2f0_0000, 0x640_0000];
    const WITH_PAGES: usize = 3;
    // SAFETY: as above.
    unsafe {
        let place = XMemVirtualAlloc(std::ptr::null(), PARTS.iter().sum(), PLACEHOLDER, LOW_MEMORY, NO_ACCESS);
        let starts = PARTS.iter().scan(place, |next, part| Some(std::mem::replace(next, next.add(*part))));
        let parts: Vec<(*mut u8, usize)> = starts.zip(PARTS).collect();
        let is_split = parts[..4].iter().all(|(at, count)| VirtualFree(at.cast(), *count, RELEASE_AND_KEEP_THE_PLACE) != 0);
        let are_reserved = parts.iter().all(|(at, count)| XMemVirtualAlloc(at.cast(), *count, REPLACE, 0x27, GRAPHICS_MEMORY) == *at);
        checks.push(("the game's low place is split and reserved", is_split && are_reserved));
        let (at, byte_count) = parts[WITH_PAGES];
        let (mut count, mut pages) = (byte_count / PAGE, vec![0u64; byte_count / PAGE]);
        let are_given = XMemAllocatePhysicalPages(0x280, &mut count, pages.as_mut_ptr()) != 0;
        let is_mapped = XMemMapPhysicalPages(at, pages.len(), pages.as_ptr()) == at;
        checks.push(("and shows pages in one part", are_given && is_mapped && holds_a_byte(at.add(byte_count - 1), 3)));
    }
}

pub fn checks() -> Vec<Check> {
    let mut checks = Vec::new();
    // SAFETY: each works on memory it takes itself.
    unsafe {
        plain(&mut checks);
        as_the_game_begins(&mut checks);
        physical(&mut checks);
    }
    checks
}
