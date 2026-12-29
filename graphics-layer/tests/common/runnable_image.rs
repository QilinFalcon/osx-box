//! A copy of the game's image that can be run, for tests that ask the game's own code. Only an
//! x86-64 test process can run it (on this Mac: under Rosetta, `--target x86_64-apple-darwin`).
#![cfg(all(target_arch = "x86_64", target_os = "macos"))]

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const PROT_EXEC: i32 = 4;
const MAP_PRIVATE: i32 = 2;
const MAP_ANON: i32 = 0x1000;
const MAP_FAILED: usize = usize::MAX;

unsafe extern "C" {
    fn mmap(address: usize, byte_count: usize, protection: i32, flags: i32, file: i32, offset: i64) -> usize;
    fn munmap(address: usize, byte_count: usize) -> i32;
}

/// What the file stores, laid out as in memory, and zeroes where it stores nothing.
pub struct RunnableImage {
    pub base: usize,
    byte_count: usize,
}

impl RunnableImage {
    pub fn new(memory_bytes: &[u8], loaded_byte_count: usize) -> Self {
        let byte_count = loaded_byte_count.max(memory_bytes.len());
        // SAFETY: an anonymous private mapping at an address the kernel picks touches nothing that exists.
        let base = unsafe { mmap(0, byte_count, PROT_READ | PROT_WRITE | PROT_EXEC, MAP_PRIVATE | MAP_ANON, -1, 0) };
        assert_ne!(base, MAP_FAILED, "mmap failed");
        // SAFETY: the mapping is new, writable and at least as long as the bytes copied into it.
        unsafe { std::ptr::copy_nonoverlapping(memory_bytes.as_ptr(), base as *mut u8, memory_bytes.len()) };
        Self { base, byte_count }
    }
}

impl Drop for RunnableImage {
    fn drop(&mut self) {
        // SAFETY: the mapping made in `new`; nothing points into it any more.
        unsafe { munmap(self.base, self.byte_count) };
    }
}
