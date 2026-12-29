//! The operating system services the take-over needs. Kept behind a trait so that everything
//! above it can be tested outside the game.

#[derive(Debug, PartialEq, Eq)]
pub enum MemoryError {
    /// The protection of the memory at this address could not be changed.
    CannotUnprotect { address: usize },
}

pub trait ProcessMemory {
    /// Memory that can be read, written and run, close enough to `address` for a 32-bit jump.
    /// It is never given back: threads may be inside code placed there at any time.
    fn allocate_near(&self, address: usize, byte_count: usize) -> Option<usize>;

    /// Runs `write` while the `byte_count` bytes at `address` can be written, then puts the
    /// protection back and tells the processor that code there may have changed.
    ///
    /// # Safety
    /// `address..address + byte_count` must be mapped memory of this process.
    unsafe fn write_protected(&self, address: usize, byte_count: usize, write: &mut dyn FnMut()) -> Result<(), MemoryError>;
}

/// The furthest a relative jump reaches, with room to spare for the size of what is jumped between.
#[cfg(any(windows, all(test, target_os = "macos")))]
pub(super) const NEAR_REACH_BYTE_COUNT: usize = 0x7000_0000;

#[cfg(windows)]
pub use windows::{WindowsMemory, WindowsThreadWord};

#[cfg(windows)]
mod windows {
    use super::{MemoryError, NEAR_REACH_BYTE_COUNT, ProcessMemory};

    const MEM_COMMIT_AND_RESERVE: u32 = 0x3000;
    const PAGE_EXECUTE_READWRITE: u32 = 0x40;
    const ALLOCATION_GRANULARITY_BYTE_COUNT: usize = 0x1_0000;
    const CURRENT_PROCESS: isize = -1;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn VirtualAlloc(address: usize, byte_count: usize, allocation_type: u32, protection: u32) -> usize;
        fn VirtualProtect(address: usize, byte_count: usize, protection: u32, old_protection: *mut u32) -> i32;
        fn FlushInstructionCache(process: isize, address: usize, byte_count: usize) -> i32;
    }

    pub struct WindowsMemory;

    /// Windows keeps the first thread slots in the thread's own block, which x86-64 code reaches
    /// through `gs`: this many slots, from this displacement on, one address each. Windows'
    /// layout, the same for x86-64 code and for ARM64EC code of one process.
    const SLOTS_IN_THE_THREAD_BLOCK: u32 = 64;
    const FIRST_SLOT_IN_THE_THREAD_BLOCK: u32 = 0x1480;
    const NO_SLOT: u32 = u32::MAX;

    unsafe extern "system" {
        fn TlsAlloc() -> u32;
        fn TlsFree(slot: u32) -> i32;
        fn TlsGetValue(slot: u32) -> usize;
    }

    /// A thread slot of Windows that lies in the thread's own block.
    #[derive(Clone, Copy, Debug)]
    pub struct WindowsThreadWord {
        slot: u32,
    }

    impl WindowsThreadWord {
        /// Nothing when the process has no such slot left.
        pub fn allocate() -> Option<Self> {
            // SAFETY: asks for a slot; changes nothing that exists.
            let slot = unsafe { TlsAlloc() };
            if slot == NO_SLOT {
                return None;
            }
            if slot >= SLOTS_IN_THE_THREAD_BLOCK {
                // SAFETY: the slot just handed out, used by nobody.
                unsafe { TlsFree(slot) };
                return None;
            }
            Some(Self { slot })
        }

        pub fn word(self) -> crate::takeover::ThreadWord {
            crate::takeover::ThreadWord {
                gs_displacement: FIRST_SLOT_IN_THE_THREAD_BLOCK + self.slot * size_of::<usize>() as u32,
            }
        }

        /// What the calling thread's word holds.
        pub fn read(self) -> usize {
            // SAFETY: a slot this process allocated.
            unsafe { TlsGetValue(self.slot) }
        }
    }

    impl ProcessMemory for WindowsMemory {
        fn allocate_near(&self, address: usize, byte_count: usize) -> Option<usize> {
            let lowest = address
                .saturating_sub(NEAR_REACH_BYTE_COUNT)
                .next_multiple_of(ALLOCATION_GRANULARITY_BYTE_COUNT);
            let highest = address.saturating_add(NEAR_REACH_BYTE_COUNT);
            (lowest..highest).step_by(ALLOCATION_GRANULARITY_BYTE_COUNT).find_map(|candidate| {
                // SAFETY: asking for fresh memory at a free address changes nothing that exists; a taken address gives 0.
                let allocated = unsafe { VirtualAlloc(candidate, byte_count, MEM_COMMIT_AND_RESERVE, PAGE_EXECUTE_READWRITE) };
                (allocated != 0).then_some(allocated)
            })
        }

        unsafe fn write_protected(&self, address: usize, byte_count: usize, write: &mut dyn FnMut()) -> Result<(), MemoryError> {
            let mut old_protection = 0;
            // SAFETY: the caller guarantees the range is mapped; the old protection is put back below.
            if unsafe { VirtualProtect(address, byte_count, PAGE_EXECUTE_READWRITE, &mut old_protection) } == 0 {
                return Err(MemoryError::CannotUnprotect { address });
            }
            write();
            // SAFETY: same range as above.
            unsafe {
                VirtualProtect(address, byte_count, old_protection, &mut old_protection);
                FlushInstructionCache(CURRENT_PROCESS, address, byte_count);
            }
            Ok(())
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
pub(crate) mod mac_test_memory {
    //! Memory for the tests on macOS. On x86-64 (under Rosetta) it can be run, so installed gates
    //! are really called; on ARM it can only be written, and the tests there check bytes.
    use super::{MemoryError, ProcessMemory};

    const PROT_READ: i32 = 1;
    const PROT_WRITE: i32 = 2;
    #[cfg(target_arch = "x86_64")]
    const PROT_EXEC: i32 = 4;
    const MAP_PRIVATE: i32 = 2;
    const MAP_ANON: i32 = 0x1000;
    const MAP_FAILED: usize = usize::MAX;
    #[cfg(target_arch = "x86_64")]
    const PROTECTION: i32 = PROT_READ | PROT_WRITE | PROT_EXEC;
    #[cfg(not(target_arch = "x86_64"))]
    const PROTECTION: i32 = PROT_READ | PROT_WRITE;

    unsafe extern "C" {
        fn mmap(address: usize, byte_count: usize, protection: i32, flags: i32, file: i32, offset: i64) -> usize;
    }

    pub struct MacTestMemory;

    /// A thread key of macOS: x86-64 code finds the calling thread's value of key `k` at
    /// `gs:[8 * k]`.
    #[cfg(target_arch = "x86_64")]
    #[derive(Clone, Copy)]
    pub struct MacThreadWord {
        key: usize,
    }

    #[cfg(target_arch = "x86_64")]
    unsafe extern "C" {
        fn pthread_key_create(key: *mut usize, destructor: usize) -> i32;
        fn pthread_getspecific(key: usize) -> usize;
    }

    #[cfg(target_arch = "x86_64")]
    impl MacThreadWord {
        pub fn allocate() -> Self {
            let mut key = 0;
            // SAFETY: a key without a destructor.
            assert_eq!(unsafe { pthread_key_create(&mut key, 0) }, 0);
            Self { key }
        }

        pub fn word(self) -> crate::takeover::ThreadWord {
            crate::takeover::ThreadWord {
                gs_displacement: (self.key * size_of::<usize>()) as u32,
            }
        }

        pub fn read(self) -> usize {
            // SAFETY: a key this process made.
            unsafe { pthread_getspecific(self.key) }
        }
    }

    impl MacTestMemory {
        pub fn allocate(&self, byte_count: usize) -> usize {
            // SAFETY: an anonymous private mapping at an address the kernel picks touches nothing that exists.
            let allocated = unsafe { mmap(0, byte_count, PROTECTION, MAP_PRIVATE | MAP_ANON, -1, 0) };
            assert_ne!(allocated, MAP_FAILED, "mmap failed");
            allocated
        }
    }

    impl ProcessMemory for MacTestMemory {
        fn allocate_near(&self, address: usize, byte_count: usize) -> Option<usize> {
            // SAFETY: as in `allocate`; the address is only a hint.
            let allocated = unsafe { mmap(address, byte_count, PROTECTION, MAP_PRIVATE | MAP_ANON, -1, 0) };
            (allocated != MAP_FAILED && allocated.abs_diff(address) < super::NEAR_REACH_BYTE_COUNT).then_some(allocated)
        }

        unsafe fn write_protected(&self, _address: usize, _byte_count: usize, write: &mut dyn FnMut()) -> Result<(), MemoryError> {
            write();
            Ok(())
        }
    }
}
