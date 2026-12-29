//! The game's memory read where it lies, in this process, at the builder's calls.
use super::memory::GameMemory;

const CURRENT_PROCESS: isize = -1;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn ReadProcessMemory(process: isize, address: usize, buffer: *mut u8, byte_count: usize, read_byte_count: *mut usize) -> i32;
}

/// Reads through the system's own copy routine, which reports memory that is not there as an
/// error where a plain read would fault. The addresses are the game's words in the records of
/// a call; nothing says they are sound, and a structure whose record cannot be read is refused.
pub struct MemoryOfTheProcess;

impl GameMemory for MemoryOfTheProcess {
    fn read(&self, address: u64, into: &mut [u8]) -> bool {
        let mut read_byte_count = 0;
        // SAFETY: the routine writes at most `into.len()` bytes into `into`, or fails; it never
        // faults in this process, whatever `address` is.
        let read = unsafe {
            ReadProcessMemory(
                CURRENT_PROCESS,
                address as usize,
                into.as_mut_ptr(),
                into.len(),
                &mut read_byte_count,
            )
        };
        read != 0 && read_byte_count == into.len()
    }
}
