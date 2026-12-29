//! Our functions in the way of the game's. The first instructions of a function make room for a
//! jump, and stand with a jump back in memory of ours near the game's code, so that the game's
//! own function can still be called.
use super::{jump_to, sections_of_the_game, write};
use std::ffi::c_void;
use std::sync::{Mutex, PoisonError};
use windows_sys::Win32::System::Memory::{
    MEM_ADDRESS_REQUIREMENTS, MEM_COMMIT, MEM_EXTENDED_PARAMETER, MEM_EXTENDED_PARAMETER_0, MEM_EXTENDED_PARAMETER_1, MEM_RESERVE,
    MemExtendedParameterAddressRequirements, PAGE_EXECUTE_READWRITE, VirtualAlloc2,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const ROOM: usize = 0x1_0000;
/// `jmp` with a distance behind it.
const SHORT_JUMP: u8 = 0xe9;
const SHORT_JUMP_BYTE_COUNT: usize = 5;

/// Memory within reach of every distance in the game's code.
struct NearMemory {
    at: usize,
    used: usize,
}

static NEAR_MEMORY: Mutex<Option<NearMemory>> = Mutex::new(None);

fn take_near_memory() -> Option<NearMemory> {
    const REACH: usize = 1 << 30;
    let end = sections_of_the_game().iter().map(|section| section.at as usize + section.byte_count).max()?;
    let lowest = end.next_multiple_of(ROOM);
    let mut where_it_may_lie = MEM_ADDRESS_REQUIREMENTS {
        LowestStartingAddress: lowest as *mut c_void,
        HighestEndingAddress: (lowest + REACH - 1) as *mut c_void,
        Alignment: 0,
    };
    let mut near = MEM_EXTENDED_PARAMETER {
        Anonymous1: MEM_EXTENDED_PARAMETER_0 { _bitfield: MemExtendedParameterAddressRequirements as u64 },
        Anonymous2: MEM_EXTENDED_PARAMETER_1 { Pointer: (&raw mut where_it_may_lie).cast() },
    };
    let kind = MEM_RESERVE | MEM_COMMIT;
    // SAFETY: the requirement outlives the call.
    let at = unsafe { VirtualAlloc2(GetCurrentProcess(), std::ptr::null(), ROOM, kind, PAGE_EXECUTE_READWRITE, &mut near, 1) };
    (!at.is_null()).then_some(NearMemory { at: at as usize, used: 0 })
}

/// Code of `byte_count` bytes near the game's, made by `make` for the address it will have.
pub fn code_near_the_game(byte_count: usize, make: impl FnOnce(usize) -> Option<Vec<u8>>) -> Option<*mut u8> {
    let mut near = NEAR_MEMORY.lock().unwrap_or_else(PoisonError::into_inner);
    if near.is_none() {
        *near = take_near_memory();
    }
    let near = near.as_mut()?;
    let at = near.at + near.used;
    let code = make(at)?;
    if code.len() > byte_count || near.used + byte_count > ROOM {
        return None;
    }
    near.used = (near.used + byte_count).next_multiple_of(16);
    // SAFETY: memory of ours nobody has yet.
    unsafe { write(at as *mut u8, &code) }.then_some(at as *mut u8)
}

/// The distance for a word at `word` in code that names `target`.
pub fn distance(word: usize, target: usize) -> Option<[u8; 4]> {
    i32::try_from(target as i64 - (word as i64 + 4)).ok().map(i32::to_le_bytes)
}

/// The address named by the distance at `word`.
///
/// # Safety
/// `word` lies in the game's code.
pub unsafe fn named_at(word: *const u8) -> usize {
    // SAFETY: as the caller says.
    let distance = unsafe { word.cast::<i32>().read_unaligned() };
    (word as usize + 4).wrapping_add_signed(distance as isize)
}

/// The function at `at` still to be called as it was, which begins with `moved_byte_count`
/// bytes of whole instructions, at least five; `distance_at` is where one of them names an
/// address by its distance.
///
/// # Safety
/// As it says, and none of the instructions jumps or is jumped to.
pub unsafe fn as_it_was(at: *const u8, moved_byte_count: usize, distance_at: Option<usize>) -> Option<*mut u8> {
    // SAFETY: as the caller says.
    let mut code = unsafe { std::slice::from_raw_parts(at, moved_byte_count) }.to_vec();
    code.extend(jump_to(at as u64 + moved_byte_count as u64));
    code_near_the_game(code.len(), |place| {
        if let Some(word) = distance_at {
            // SAFETY: as the caller says.
            let named = unsafe { named_at(at.add(word)) };
            code[word..word + 4].copy_from_slice(&distance(place + word, named)?);
        }
        Some(code)
    })
}

/// The function at `at` leads to `function`, which is near the game's code.
///
/// # Safety
/// No thread of the game runs, `function` can take the calls, and what was at the first five
/// bytes was kept by `as_it_was`.
pub unsafe fn lead(at: *mut u8, function: *const u8) -> Option<()> {
    let distance = distance(at as usize + 1, function as usize)?;
    let mut jump = [SHORT_JUMP; SHORT_JUMP_BYTE_COUNT];
    jump[1..].copy_from_slice(&distance);
    // SAFETY: as the caller says.
    unsafe { write(at, &jump) }.then_some(())
}

/// As `way_to`, for a function that takes one word: the second it is given is the address its
/// call goes back to.
pub fn with_its_caller(function: *const c_void) -> Option<*mut u8> {
    // mov rdx, [rsp]
    let mut code = vec![0x48, 0x8b, 0x14, 0x24];
    code.extend(jump_to(function as u64));
    code_near_the_game(code.len(), |_| Some(code))
}

/// A jump near the game's code to a function of ours, wherever that lies.
pub fn way_to(function: *const c_void) -> Option<*mut u8> {
    let jump = jump_to(function as u64);
    code_near_the_game(jump.len(), |_| Some(jump.to_vec()))
}
