//! The start: Wine has loaded the game and bound its imports, among them this library. The
//! first instruction of the game's entry point leads here, once; the entry then has its bytes
//! back and the game runs.
mod building;
mod controls;
mod detours;
mod drawn_things;
mod frozen_too_long;
mod import_slots;
#[cfg(not(feature = "without-the-layer"))]
mod interface_plane;
#[cfg_attr(feature = "without-the-layer", allow(dead_code))]
mod menus;
mod picture;
mod prompts;
#[cfg(not(feature = "without-the-layer"))]
mod slow_frames;
#[cfg(not(feature = "without-the-layer"))]
mod where_threads_stand;
mod stand_in;
pub mod the_end;
mod the_stop;
#[cfg_attr(feature = "without-the-layer", allow(dead_code))]
mod trainer;
mod watched_imports;
#[cfg_attr(feature = "without-the-layer", allow(dead_code))]
mod wide_range;
mod what_happened;
mod what_it_says;
#[cfg(not(feature = "without-the-layer"))]
mod with_the_layer;
#[cfg(feature = "without-the-layer")]
mod without_the_layer;
#[cfg_attr(feature = "without-the-layer", allow(dead_code))]
mod world;

use crate::audio::sound_thread;
use crate::files::direct;
use crate::instructions::{self, Function};
use crate::memory::edge::FreeVirtualMemory;
use std::ffi::c_void;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HMODULE, TRUE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    FlushInstructionCache, IMAGE_DIRECTORY_ENTRY_EXCEPTION, IMAGE_NT_HEADERS64, IMAGE_SCN_MEM_EXECUTE, IMAGE_SCN_MEM_READ,
    IMAGE_SCN_MEM_WRITE, IMAGE_SECTION_HEADER,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH, IMAGE_DOS_HEADER};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// The others only tell what happens.
const WITHOUT_WHICH_IT_CANNOT_RUN: [&str; 4] = ["VirtualFree", "DefWindowProcA", "CreateFileW", "ReadFile"];

/// `jmp [rip+0]` with the address behind it.
const JUMP_BYTE_COUNT: usize = 14;

struct Entry {
    at: *mut u8,
    bytes: [u8; JUMP_BYTE_COUNT],
}

// SAFETY: the address of code that stands as long as the process.
unsafe impl Send for Entry {}
// SAFETY: as above.
unsafe impl Sync for Entry {}

static ENTRY: OnceLock<Entry> = OnceLock::new();

fn image_of_the_game() -> *mut u8 {
    // SAFETY: no name asks for the program's own module.
    unsafe { GetModuleHandleW(std::ptr::null()) }.cast()
}

/// The headers of the game's image, as Wine has checked them.
fn headers(image: *const u8) -> *const IMAGE_NT_HEADERS64 {
    // SAFETY: the image is loaded, so it starts with this header.
    unsafe { image.offset((*image.cast::<IMAGE_DOS_HEADER>()).e_lfanew as isize).cast() }
}

/// # Safety
/// The bytes at `at` are the game's, and no thread uses them now.
unsafe fn write(at: *mut u8, bytes: &[u8]) -> bool {
    let mut before = 0;
    // SAFETY: as the caller says; the pages get back the rights they had.
    unsafe {
        if VirtualProtect(at.cast(), bytes.len(), PAGE_READWRITE, &mut before) == 0 {
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
        VirtualProtect(at.cast(), bytes.len(), before, &mut before) != 0
            && FlushInstructionCache(GetCurrentProcess(), at.cast(), bytes.len()) != 0
    }
}

fn jump_to(target: u64) -> [u8; JUMP_BYTE_COUNT] {
    let mut jump = [0xff, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    jump[6..].copy_from_slice(&target.to_le_bytes());
    jump
}

struct SectionOfTheGame {
    at: *mut u8,
    byte_count: usize,
    is_code: bool,
    /// Read and never written: constants and tables of functions. Some sections cannot be read.
    is_constant: bool,
}

fn sections_of_the_game() -> Vec<SectionOfTheGame> {
    let image = image_of_the_game();
    // SAFETY: the table of a loaded image, which Wine has read too.
    unsafe {
        let headers = headers(image);
        let first = (&raw const (*headers).OptionalHeader).byte_add((*headers).FileHeader.SizeOfOptionalHeader.into());
        let table = std::slice::from_raw_parts(first.cast::<IMAGE_SECTION_HEADER>(), (*headers).FileHeader.NumberOfSections.into());
        let read = |section: &IMAGE_SECTION_HEADER| SectionOfTheGame {
            at: image.add(section.VirtualAddress as usize),
            byte_count: section.Misc.VirtualSize as usize,
            is_code: section.Characteristics & IMAGE_SCN_MEM_EXECUTE != 0,
            is_constant: section.Characteristics & (IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE | IMAGE_SCN_MEM_EXECUTE) == IMAGE_SCN_MEM_READ,
        };
        table.iter().map(read).collect()
    }
}

/// The first section with code, where all functions of the game are.
fn code_of_the_game() -> Option<(*mut u8, &'static [u8])> {
    let section = sections_of_the_game().into_iter().find(|section| section.is_code)?;
    // SAFETY: the image stays loaded as long as the process.
    Some((section.at, unsafe { std::slice::from_raw_parts(section.at, section.byte_count) }))
}

/// Puts something the emulator knows in the place of each instruction it does not. False where
/// one cannot be written.
/// `HOST_RECORDING_BLOCKS=<count>`: the game's pool of blocks its recorders write lists into, 32 of 256 KB
/// as built (`mov r14d, 20h ; mov r15d, 40000h` where the pool is made). A recorder that finds none sleeps.
fn recording_blocks() {
    const AT: usize = 0x5C5_FF4A;
    const AS_BUILT: [u8; 12] = [0x41, 0xBE, 0x20, 0, 0, 0, 0x41, 0xBF, 0, 0, 4, 0];
    let Some(count) = std::env::var("HOST_RECORDING_BLOCKS").ok().and_then(|text| text.parse::<u32>().ok()) else { return };
    // SAFETY: inside the game's image; no thread of the game runs yet.
    unsafe {
        let at = image_of_the_game().add(AT);
        if std::slice::from_raw_parts(at, AS_BUILT.len()) != AS_BUILT || !(32..=256).contains(&count) {
            eprintln!("host: the pool of recording blocks is not where it was looked for, or {count} is no count for it");
            return;
        }
        let written = write(at.add(2), &count.to_le_bytes());
        eprintln!("host: {count} recording blocks instead of 32: {}", if written { "written" } else { "NOT written" });
    }
}

fn replace_instructions() -> bool {
    let image = image_of_the_game();
    // SAFETY: the tables of a loaded image, which Wine has read too; no thread of the game runs
    // yet, and nothing holds the code while it is written.
    unsafe {
        let table = (*headers(image)).OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_EXCEPTION as usize];
        let functions = std::slice::from_raw_parts(
            image.add(table.VirtualAddress as usize).cast::<Function>(),
            table.Size as usize / size_of::<Function>(),
        );
        let mut count = 0;
        for section in sections_of_the_game().into_iter().filter(|section| section.is_code) {
            let code = section.at;
            let begins = code.offset_from_unsigned(image) as u32;
            let found = instructions::replacements(std::slice::from_raw_parts(code, section.byte_count), begins, functions);
            count += found.len();
            if !found.into_iter().all(|(place, bytes)| write(code.add(place), &bytes)) {
                return false;
            }
        }
        eprintln!("host: {count} instructions the emulator does not know are replaced");
    }
    true
}

/// Ends the run before the game has started, with the reason.
fn cannot_start(why: &str) -> ! {
    eprintln!("host: the game is not started: {why}");
    std::process::exit(1)
}

/// Where the game's entry point leads.
#[unsafe(no_mangle)]
pub extern "system" fn StartTheGame() -> u32 {
    let Some(entry) = ENTRY.get() else { cannot_start("its entry point was not found") };
    // SAFETY: the entry's own bytes, on the only thread of the game.
    if !unsafe { write(entry.at, &entry.bytes) } {
        cannot_start("its entry point cannot be written");
    }
    if !replace_instructions() {
        cannot_start("an instruction the emulator does not know cannot be replaced");
    }
    recording_blocks();
    let Some(folder) = crate::settings::own_folder() else { cannot_start("the launcher names no folder of the host's own") };
    if let Err(why) = what_happened::keep(&folder) {
        cannot_start(&format!("nothing can be written into {}: {why}", folder.display()));
    }
    let Some(sleep) = detours::with_its_caller(sound_thread::sleep as *const c_void) else { cannot_start("no memory near its code") };
    let of_one = [("VirtualFree", FreeVirtualMemory as *const c_void), ("Sleep", sleep.cast_const().cast())];
    for (name, function) in of_one.into_iter().chain(the_end::STAND_INS).chain(direct::STAND_INS).chain(what_it_says::STAND_INS) {
        // SAFETY: each function has the signature of the one whose slot it takes.
        if !unsafe { import_slots::replace(name, function) } {
            if WITHOUT_WHICH_IT_CANNOT_RUN.contains(&name) {
                cannot_start(&format!("it does not import {name} once"));
            }
            eprintln!("host: the game does not import {name} once, the host does not stand in for it");
        }
    }
    #[cfg(feature = "without-the-layer")]
    crate::memory::edge::tell(without_the_layer::LISTENER);
    #[cfg(not(feature = "without-the-layer"))]
    if let Err(why) = with_the_layer::start(&folder) {
        cannot_start(&why);
    }
    // Behind the layer: it knows the game's functions by their instructions, as they were built.
    let changed = picture::change();
    #[cfg(not(feature = "without-the-layer"))]
    let changed = changed.and_then(|()| menus::change());
    let changed = changed.and_then(|()| drawn_things::change()).and_then(|()| controls::change());
    #[cfg(not(feature = "without-the-layer"))]
    let changed = changed.and_then(|()| interface_plane::change()).and_then(|()| world::change()).and_then(|()| wide_range::change()).and_then(|()| frozen_too_long::change()).and_then(|()| trainer::change());
    if let Err(why) = changed {
        cannot_start(&why);
    }
    prompts::change();
    building::watch();
    #[cfg(not(feature = "without-the-layer"))]
    if let Err(why) = slow_frames::watch(&folder) {
        eprintln!("host: slow frames are not written down: {why}");
    }
    #[cfg(not(feature = "without-the-layer"))]
    where_threads_stand::watch(&folder);
    // SAFETY: the entry takes no words.
    if !unsafe { crate::native::enter(host_native::Entry::ShowIcon, &mut ()) } {
        eprintln!("host: the game has no icon: the launcher names no picture");
    }
    watched_imports::watch();
    // SAFETY: the entry point of a program takes nothing and gives its exit code.
    let run: extern "system" fn() -> u32 = unsafe { std::mem::transmute(entry.at) };
    run()
}

fn lead_the_entry_here(this_module: HMODULE) -> Option<()> {
    let image = image_of_the_game();
    // SAFETY: the headers of a loaded image; the entry point is the game's code.
    let (at, bytes) = unsafe {
        let at = image.add((*headers(image)).OptionalHeader.AddressOfEntryPoint as usize);
        (at, at.cast::<[u8; JUMP_BYTE_COUNT]>().read())
    };
    ENTRY.set(Entry { at, bytes }).ok()?;
    // SAFETY: this module exports the name. Its address as the loader gives it can be reached
    // from the game's x86 code.
    let ours = unsafe { GetProcAddress(this_module, c"StartTheGame".as_ptr().cast())? };
    // SAFETY: the game has no thread that runs yet.
    unsafe { write(at, &jump_to(ours as usize as u64)) }.then_some(())
}

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(this_module: HMODULE, why: u32, _: *mut c_void) -> i32 {
    if why == DLL_PROCESS_DETACH {
        what_happened::write_down();
    }
    if why == DLL_PROCESS_ATTACH && lead_the_entry_here(this_module).is_none() {
        eprintln!("host: the game's entry point cannot be led to the host");
        return 0;
    }
    TRUE
}
