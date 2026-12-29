//! The functions of `xmem` as the game calls them, and the process's memory behind them.
use super::kinds::{Asked, Attributes, PAGE_64K, asked_of_windows};
use super::physical_pages::{NO_PAGE, NoPages, PhysicalPages, Run};
use super::{Bytes, Listener};
use crate::native;
use crate::refusals::{give_up, refuse};
use host_native::{CountUsed, Entry, ShowNothing, ShowPages};
use light_packs::Lies;
use rangemap::{RangeMap, RangeSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{
    MEM_ADDRESS_REQUIREMENTS, MEM_COMMIT, MEM_EXTENDED_PARAMETER, MEM_EXTENDED_PARAMETER_0, MEM_EXTENDED_PARAMETER_1,
    MEM_PRESERVE_PLACEHOLDER, MEM_RELEASE, MEM_RESERVE, MemExtendedParameterAddressRequirements, PAGE_READWRITE, VirtualAlloc2,
    VirtualFree,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const YES: i32 = 1;
const NO: i32 = 0;

#[derive(Default)]
struct Memory {
    pages: PhysicalPages,
    /// What `XMemVirtualAlloc` gave, by the address it starts at.
    reserved: RangeMap<u64, u64>,
    /// Of those, where the game shows its physical pages.
    for_pages: RangeSet<u64>,
}

static MEMORY: Mutex<Option<Memory>> = Mutex::new(None);
static LISTENER: OnceLock<Listener> = OnceLock::new();

fn with_memory<Answer>(what: impl FnOnce(&mut Memory) -> Answer) -> Answer {
    let mut memory: MutexGuard<Option<Memory>> = MEMORY.lock().unwrap_or_else(PoisonError::into_inner);
    what(memory.get_or_insert_default())
}

/// From now on `listener` hears what becomes of the game's memory. Before the game runs.
pub fn tell(listener: Listener) -> bool {
    LISTENER.set(listener).is_ok()
}

fn told(say: impl FnOnce(&Listener)) {
    if let Some(listener) = LISTENER.get() {
        say(listener);
    }
}

fn take(address: *const c_void, asked: &Asked) -> *mut c_void {
    let mut where_it_may_lie = MEM_ADDRESS_REQUIREMENTS {
        LowestStartingAddress: asked.lies.start as *mut c_void,
        HighestEndingAddress: (asked.lies.end - 1) as *mut c_void,
        Alignment: asked.alignment as usize,
    };
    let mut aligned = MEM_EXTENDED_PARAMETER {
        Anonymous1: MEM_EXTENDED_PARAMETER_0 { _bitfield: MemExtendedParameterAddressRequirements as u64 },
        Anonymous2: MEM_EXTENDED_PARAMETER_1 { Pointer: (&raw mut where_it_may_lie).cast() },
    };
    let has_choice = address.is_null();
    // SAFETY: the requirement outlives the call; an address the game names is refused by
    // Windows where it is not the game's to take.
    unsafe {
        VirtualAlloc2(
            GetCurrentProcess(),
            address,
            asked.byte_count as usize,
            asked.kind,
            asked.protection,
            if has_choice { &mut aligned } else { std::ptr::null_mut() },
            has_choice.into(),
        )
    }
}

fn taken(address: *const c_void, asked: Asked) -> *mut c_void {
    // A part of such a place can be reserved again, which changes nothing there.
    if asked.shows_pages && with_memory(|memory| memory.for_pages.contains(&(address as u64))) {
        return address.cast_mut();
    }
    let at = take(address, &asked);
    if at.is_null() {
        refuse("XMemVirtualAlloc", format_args!("Windows gave no memory: {}", std::io::Error::last_os_error()));
        return at;
    }
    let bytes = Bytes { at: at as u64, count: asked.byte_count };
    if asked.kind & MEM_RESERVE != 0 || address.is_null() {
        with_memory(|memory| {
            memory.reserved.insert(bytes.at..bytes.at + bytes.count, bytes.at);
            if asked.shows_pages {
                memory.for_pages.insert(bytes.at..bytes.at + bytes.count);
            }
        });
    }
    if asked.is_committed {
        told(|listener| (listener.committed)(bytes));
    } else if asked.kind & MEM_RESERVE != 0 {
        told(|listener| (listener.reserved)(bytes));
    }
    at
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemVirtualAlloc(
    address: *const c_void,
    byte_count: usize,
    kind: u32,
    attributes: u64,
    protection: u32,
) -> *mut c_void {
    match asked_of_windows(byte_count as u64, kind, attributes, protection) {
        Ok(asked) => taken(address, asked),
        Err(why) => {
            refuse("XMemVirtualAlloc", why);
            std::ptr::null_mut()
        }
    }
}

/// The game's `VirtualFree`, which also gives back what `XMemVirtualAlloc` gave.
///
/// # Safety
/// As of `VirtualFree`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn FreeVirtualMemory(address: *mut c_void, byte_count: usize, kind: u32) -> i32 {
    let at = address as u64;
    let goes = with_memory(|memory| {
        let (whole, _) = memory.reserved.get_key_value(&at)?;
        let end = if byte_count == 0 { whole.end } else { whole.end.min(at + byte_count as u64) };
        let bytes = Bytes { at, count: end - at };
        let kept = whole.end;
        if kind & MEM_RELEASE != 0 {
            memory.reserved.remove(at..end);
            memory.for_pages.remove(at..end);
            if kind & MEM_PRESERVE_PLACEHOLDER != 0 {
                memory.reserved.insert(at..end, at);
                if end < kept {
                    memory.reserved.insert(end..kept, end);
                }
            }
        }
        Some((bytes, memory.pages.hide(bytes)))
    });
    if let Some((bytes, views)) = goes {
        told(|listener| (listener.taken_away)(bytes));
        // The pages leave these addresses before Windows frees them.
        views.into_iter().for_each(|view| _ = show_nothing(view));
        with_memory(let_go);
    }
    // SAFETY: as the caller says.
    unsafe { VirtualFree(address, byte_count, kind) }
}

fn show_nothing(view: Bytes) -> bool {
    // SAFETY: the view showed pages of the game, which gives it up in this call.
    unsafe { native::enter(Entry::ShowNothing, &mut ShowNothing { at: view.at, byte_count: view.count }) }
}

/// The sections whose pages are all freed and shown nowhere any more.
fn let_go(memory: &mut Memory) {
    memory.pages.let_go().into_iter().for_each(|section| told(|listener| (listener.section_freed)(section.handle)));
}

fn used(bytes: Bytes) -> u64 {
    let mut words = CountUsed { at: bytes.at, byte_count: bytes.count, used: 0 };
    // SAFETY: addresses of a place the game reserved.
    if unsafe { native::enter(Entry::CountUsed, &mut words) } { words.used } else { 0 }
}

/// Says the first few with their addresses and counts the others.
fn refuse_at(said: &AtomicU32, asked: &'static str, bytes: Bytes, why: impl std::fmt::Display) {
    const MOST_SAID: u32 = 24;
    if said.fetch_add(1, Ordering::Relaxed) < MOST_SAID {
        refuse(asked, format_args!("{:#x} bytes at {:#x}: {why}", bytes.count, bytes.at));
    } else {
        refuse(asked, "more of them");
    }
}

/// The places for pages that somebody used and that show none: whoever reads there finds zeros.
/// For the end of a run: it looks through all of them.
pub fn used_without_pages() -> String {
    const AT_ONCE: u64 = 64 << 20;
    let Ok(memory) = MEMORY.try_lock() else { return String::new() };
    let Some(memory) = memory.as_ref() else { return String::new() };
    let places = memory.for_pages.iter().map(|place| Bytes { at: place.start, count: place.end - place.start });
    let empty = places.flat_map(|place| memory.pages.without_pages(place));
    let pieces = empty.flat_map(|empty| {
        let end = empty.at + empty.count;
        (empty.at..end).step_by(AT_ONCE as usize).map(move |at| Bytes { at, count: AT_ONCE.min(end - at) })
    });
    let found: Vec<(Bytes, u64)> = pieces.map(|piece| (piece, used(piece))).filter(|(_, used)| *used != 0).collect();
    let all: u64 = found.iter().map(|(_, used)| used).sum();
    let line = |(piece, used): &(Bytes, u64)| format!("{used:>10x} bytes of the {:x} at {:x}\n", piece.count, piece.at);
    format!("{all:#x} bytes were used and show no pages\n{}", found.iter().map(line).collect::<String>())
}

/// The new pages come over the old ones and the listener hears of them alone, so that at no
/// moment nothing is there: what the GPU has once lost of an address does not come back.
fn show(memory: &mut Memory, run: Run) -> bool {
    let mut words = ShowPages { at: run.view.at, source: run.section.at + run.offset, byte_count: run.view.count };
    // SAFETY: the pages lie in a section that stands, and the game names addresses it reserved.
    if !unsafe { native::enter(Entry::ShowPages, &mut words) } {
        return false;
    }
    memory.pages.is_shown(run);
    told(|listener| (listener.view_mapped)(run.view, run.section.handle, run.offset));
    let_go(memory);
    true
}

fn hide(memory: &mut Memory, bytes: Bytes) -> bool {
    let are_hidden = memory.pages.hide(bytes).into_iter().all(|view| {
        told(|listener| (listener.taken_away)(view));
        show_nothing(view)
    });
    let_go(memory);
    are_hidden
}

fn page_at(at: u64) -> Bytes {
    Bytes { at, count: PAGE_64K }
}

/// Shows the pages at the addresses, or hides what an address shows where no page is given for it.
/// Where one of the pages cannot be shown, nothing changes.
fn map(addresses: impl Iterator<Item = u64>, pages: Option<&[u64]>) -> Result<bool, NoPages> {
    with_memory(|memory| match pages {
        None => Ok(addresses.map(page_at).all(|page| hide(memory, page))),
        Some(words) => {
            let (empty, shown): (Vec<_>, Vec<_>) = addresses.zip(words.iter().copied()).partition(|(_, word)| *word == NO_PAGE);
            let runs = memory.pages.runs(shown)?;
            Ok(empty.into_iter().all(|(at, _)| hide(memory, page_at(at))) && runs.into_iter().all(|run| show(memory, run)))
        }
    })
}

const NOT_MAPPED: &str = "macOS does not map the pages";

/// # Safety
/// `words` is null or `count` words of the game's.
unsafe fn list<'a>(words: *const u64, count: usize) -> Option<&'a [u64]> {
    // SAFETY: as the caller says.
    (!words.is_null()).then(|| unsafe { std::slice::from_raw_parts(words, count) })
}

/// # Safety
/// `pages` is null or `count` words.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XMemMapPhysicalPages(address: *mut c_void, count: usize, pages: *const u64) -> *mut c_void {
    let at = address as u64;
    // SAFETY: as the caller says.
    let pages = unsafe { list(pages, count) };
    match map((0..count as u64).map(|page| at + page * PAGE_64K), pages) {
        Ok(true) => return address,
        Ok(false) => refuse("XMemMapPhysicalPages", NOT_MAPPED),
        Err(why) => refuse("XMemMapPhysicalPages", why),
    }
    std::ptr::null_mut()
}

/// The game goes on whatever the answer is (140f2cc47), so there is none for a failure.
///
/// # Safety
/// `addresses` is `count` words, `pages` null or as many.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XMemMapPhysicalPagesScatter(addresses: *const u64, count: usize, pages: *const u64) -> i32 {
    // SAFETY: as the caller says.
    let (addresses, pages) = unsafe { (list(addresses, count).unwrap_or_default(), list(pages, count)) };
    match map(addresses.iter().copied(), pages) {
        Ok(true) => YES,
        Ok(false) => give_up("XMemMapPhysicalPagesScatter", NOT_MAPPED),
        Err(why) => give_up("XMemMapPhysicalPagesScatter", why),
    }
}

/// For the page mappings the game asks of a queue: `pages_at` 0 hides what `at` shows.
pub fn show_pages_of_a_pool(at: u64, byte_count: u64, pages_at: u64) -> bool {
    with_memory(|memory| {
        if pages_at == 0 {
            return hide(memory, Bytes { at, count: byte_count });
        }
        static SAID: AtomicU32 = AtomicU32::new(0);
        let refused = |why: String| {
            refuse_at(&SAID, "a mapping the game asked of a queue", Bytes { at, count: byte_count }, why);
            false
        };
        match memory.pages.runs_as_shown_at(at, byte_count, pages_at) {
            Ok(runs) => runs.into_iter().all(|run| show(memory, run)) || refused(NOT_MAPPED.into()),
            Err(why) => refused(why.to_string()),
        }
    })
}

/// # Safety
/// `count` is the game's word, with how many pages it wants; `pages` has room for them.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XMemAllocatePhysicalPages(_kind: u32, count: *mut usize, pages: *mut u64) -> i32 {
    // SAFETY: as the caller says.
    let page_count = unsafe { *count };
    let section = LISTENER.get().and_then(|listener| (listener.make_section)(page_count as u64 * PAGE_64K));
    let Some(section) = section else {
        refuse("XMemAllocatePhysicalPages", "the layer makes no section for the pages");
        return NO;
    };
    match with_memory(|memory| memory.pages.take(section, page_count as u32)) {
        Ok(words) => {
            // SAFETY: as the caller says.
            words.enumerate().for_each(|(index, word)| unsafe { pages.add(index).write(word) });
            YES
        }
        Err(why) => {
            told(|listener| (listener.section_freed)(section.handle));
            refuse("XMemAllocatePhysicalPages", why);
            NO
        }
    }
}

/// # Safety
/// `pages` is `count` words.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XMemFreePhysicalPages(count: usize, pages: *const u64) -> i32 {
    // SAFETY: as the caller says.
    let words = unsafe { list(pages, count) }.unwrap_or_default();
    let mut are_all_freed = YES;
    for word in words {
        with_memory(|memory| match memory.pages.free(*word) {
            Ok(()) => let_go(memory),
            Err(why) => {
                refuse("XMemFreePhysicalPages", why);
                are_all_freed = NO;
            }
        });
    }
    are_all_freed
}

/// The game reads how much is free before it takes memory for a dump of a crash. It is told
/// that nothing is, so it takes none.
///
/// # Safety
/// `statistics` has room for the record.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XMemGetWorkingSetStatistics(_which: u32, statistics: *mut [u8; 0x78]) -> i32 {
    // SAFETY: as the caller says.
    unsafe { statistics.write([0; 0x78]) };
    YES
}

/// Memory for development tools: a console of a player has none.
#[unsafe(no_mangle)]
pub extern "system" fn XMemIsToolsMemAvailable() -> i32 {
    NO
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemTransferMemory(_from: u32, _byte_count: usize) -> i32 {
    refuse("XMemTransferMemory", "there is no memory for development tools");
    NO
}

#[link(name = "ucrtbase", kind = "raw-dylib")]
unsafe extern "C" {
    fn _aligned_malloc(byte_count: usize, alignment: usize) -> *mut c_void;
    fn _aligned_free(memory: *mut c_void);
}

#[unsafe(no_mangle)]
pub extern "system" fn XMemAllocDefault(byte_count: usize, attributes: u64) -> *mut c_void {
    let attributes = Attributes(attributes);
    if !attributes.is_of_whole_pages() {
        // SAFETY: the alignment is a power of two.
        return unsafe { _aligned_malloc(byte_count, attributes.alignment() as usize) };
    }
    let alignment = attributes.alignment().max(PAGE_64K);
    let byte_count = (byte_count as u64).next_multiple_of(PAGE_64K);
    let asked = Asked {
        byte_count,
        kind: MEM_RESERVE | MEM_COMMIT,
        protection: PAGE_READWRITE,
        alignment,
        lies: attributes.lies(),
        is_committed: true,
        shows_pages: false,
    };
    taken(std::ptr::null(), asked)
}

/// # Safety
/// `XMemAllocDefault` gave the memory for the same attributes.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XMemFreeDefault(memory: *mut c_void, attributes: u64) {
    // SAFETY: as the caller says.
    unsafe {
        if Attributes(attributes).is_of_whole_pages() {
            FreeVirtualMemory(memory, 0, MEM_RELEASE);
        } else {
            _aligned_free(memory);
        }
    }
}

/// The two functions a game may export to take the place of the default allocator.
#[repr(C)]
#[derive(Clone, Copy)]
struct AllocatorOfTheGame {
    take: unsafe extern "system" fn(usize, u64) -> *mut c_void,
    give_back: unsafe extern "system" fn(*mut c_void, u64),
}

fn allocator() -> AllocatorOfTheGame {
    static ALLOCATOR: OnceLock<AllocatorOfTheGame> = OnceLock::new();
    *ALLOCATOR.get_or_init(|| {
        const OURS: AllocatorOfTheGame = AllocatorOfTheGame { take: take_by_default, give_back: XMemFreeDefault };
        unsafe extern "system" fn take_by_default(byte_count: usize, attributes: u64) -> *mut c_void {
            XMemAllocDefault(byte_count, attributes)
        }
        // SAFETY: the program's own module and an ended name; what the game exports by it is
        // the pair, which stands as long as the game's image.
        unsafe {
            let of_the_game = GetProcAddress(GetModuleHandleW(std::ptr::null()), c"__XMemAllocationHooks__".as_ptr().cast());
            of_the_game.map_or(OURS, |pair| (pair as *const AllocatorOfTheGame).read())
        }
    })
}

/// # Safety
/// As the game calls it.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XMemAlloc(byte_count: usize, attributes: u64) -> *mut c_void {
    // SAFETY: as the caller says.
    unsafe { (allocator().take)(byte_count, attributes) }
}

/// # Safety
/// `XMemAlloc` gave the memory for the same attributes.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XMemFree(memory: *mut c_void, attributes: u64) {
    // SAFETY: as the caller says.
    unsafe { (allocator().give_back)(memory, attributes) }
}

pub fn about_to_bring(bytes: Bytes) {
    told(|listener| (listener.about_to_bring)(bytes));
}

/// Before the game is told of them.
pub fn brought(bytes: Bytes, lies: Lies) {
    told(|listener| (listener.brought)(bytes, lies));
}

/// Where the bytes of physical pages lie, for one who writes them without a mapping.
///
/// # Safety
/// `pages` has a word for each page the bytes reach.
pub unsafe fn places_in_pages(pages: *const u64, offset: u64, byte_count: u64) -> Result<Vec<Bytes>, NoPages> {
    let page_count = (offset + byte_count).div_ceil(PAGE_64K) as usize;
    // SAFETY: as the caller says.
    let pages = unsafe { list(pages, page_count) }.unwrap_or_default();
    with_memory(|memory| memory.pages.places(pages, offset, byte_count))
}
