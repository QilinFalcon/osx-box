//! The same pages at two addresses, and addresses that show none.
use super::{CountUsed, ReadMemory, ShowNothing, ShowPages};
use mach2::kern_return::KERN_SUCCESS;
use mach2::traps::mach_task_self;
use mach2::vm::{mach_vm_read_overwrite, mach_vm_remap};
use mach2::vm_inherit::VM_INHERIT_SHARE;
use mach2::vm_statistics::{VM_FLAGS_FIXED, VM_FLAGS_OVERWRITE};
use std::ffi::c_void;

const SHARED_AND_NOT_COPIED: i32 = 0;

/// # Safety
/// `words` is a `ShowPages` whose two ranges are whole pages of this process, and nobody uses
/// what `at` showed any more.
pub unsafe extern "C" fn show_pages(words: *mut c_void) -> i32 {
    // SAFETY: as the caller says.
    let ShowPages { at, source, byte_count } = unsafe { words.cast::<ShowPages>().read() };
    let mut shown_at = at;
    let (mut protection, mut most_protection) = (0, 0);
    // SAFETY: the task is this process; the target is named by the caller and replaced whole.
    unsafe {
        mach_vm_remap(
            mach_task_self(),
            &mut shown_at,
            byte_count,
            0,
            VM_FLAGS_FIXED | VM_FLAGS_OVERWRITE,
            mach_task_self(),
            source,
            SHARED_AND_NOT_COPIED,
            &mut protection,
            &mut most_protection,
            VM_INHERIT_SHARE,
        )
    }
}

/// # Safety
/// `words` is a `ShowNothing` whose range is whole pages of this process that nobody uses.
pub unsafe extern "C" fn show_nothing(words: *mut c_void) -> i32 {
    // SAFETY: as the caller says.
    let ShowNothing { at, byte_count } = unsafe { words.cast::<ShowNothing>().read() };
    let flags = libc::MAP_PRIVATE | libc::MAP_ANON | libc::MAP_FIXED | libc::MAP_NORESERVE;
    let rights = libc::PROT_READ | libc::PROT_WRITE;
    // SAFETY: as above.
    let mapped = unsafe { libc::mmap(at as *mut c_void, byte_count as usize, rights, flags, -1, 0) };
    if mapped == libc::MAP_FAILED { libc::EINVAL } else { KERN_SUCCESS }
}

/// macOS copies, and where there is no memory it says so and no fault comes of it.
///
/// # Safety
/// `words` is a `ReadMemory` whose `out` has room.
pub unsafe extern "C" fn read_memory(words: *mut c_void) -> i32 {
    // SAFETY: as the caller says.
    let ReadMemory { at, byte_count, out } = unsafe { words.cast::<ReadMemory>().read() };
    let mut copied = 0;
    // SAFETY: as above; the task is this process.
    unsafe { mach_vm_read_overwrite(mach_task_self(), at, byte_count, out, &mut copied) }
}

/// macOS gives an address its memory when it is first used, so what has none was not used.
/// macOS answers with a byte for each page as this process counts them, and in a process of Wine
/// a page is 4 KiB, not the Mac's 16.
///
/// # Safety
/// `words` is a `CountUsed` whose range is whole pages of this process.
pub unsafe extern "C" fn count_used(words: *mut c_void) -> i32 {
    /// Of `sys/mman.h`.
    const MINCORE_PAGED_OUT: i32 = 0x20;
    const HAS_MEMORY: u8 = (libc::MINCORE_INCORE | MINCORE_PAGED_OUT) as u8;
    // SAFETY: as the caller says; the other call asks for a number.
    let (words, page) = unsafe { (&mut *words.cast::<CountUsed>(), libc::sysconf(libc::_SC_PAGESIZE) as usize) };
    let mut pages = [0_u8; 4096];
    let (mut at, end) = (words.at as usize, (words.at + words.byte_count) as usize);
    words.used = 0;
    while at < end {
        let count = ((end - at) / page).min(pages.len());
        // SAFETY: a byte for each page.
        if count == 0 || unsafe { libc::mincore(at as *const c_void, count * page, pages.as_mut_ptr().cast()) } != 0 {
            return libc::EINVAL;
        }
        words.used += (pages[..count].iter().filter(|page| **page & HAS_MEMORY != 0).count() * page) as u64;
        at += count * page;
    }
    KERN_SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: usize = 64 << 10;

    fn pages(count: usize) -> *mut u8 {
        let rights = libc::PROT_READ | libc::PROT_WRITE;
        // SAFETY: new memory where the system likes.
        let at = unsafe { libc::mmap(std::ptr::null_mut(), count * PAGE, rights, libc::MAP_SHARED | libc::MAP_ANON, -1, 0) };
        assert_ne!(at, libc::MAP_FAILED);
        at.cast()
    }

    #[test]
    fn a_write_at_one_address_is_read_at_the_other_until_nothing_is_shown_there() {
        let (source, view) = (pages(2), pages(1));
        let mut shown = ShowPages { at: view as u64, source: source as u64 + PAGE as u64, byte_count: PAGE as u64 };
        let mut nothing = ShowNothing { at: view as u64, byte_count: PAGE as u64 };
        // SAFETY: all of it is this test's own memory.
        unsafe {
            assert_eq!(show_pages((&raw mut shown).cast()), KERN_SUCCESS);
            view.write_volatile(7);
            assert_eq!(source.add(PAGE).read_volatile(), 7);
            assert_eq!(show_nothing((&raw mut nothing).cast()), KERN_SUCCESS);
            assert_eq!(source.add(PAGE).read_volatile(), 7, "the pages stay where they were");
            let mut used = CountUsed { at: view as u64, byte_count: PAGE as u64, used: 1 };
            assert_eq!((count_used((&raw mut used).cast()), used.used), (KERN_SUCCESS, 0));
            assert_eq!(view.read_volatile(), 0, "and here there are zeros");
            assert_eq!((count_used((&raw mut used).cast()), used.used), (KERN_SUCCESS, 16 << 10));
        }
    }

    #[test]
    fn memory_is_read_and_where_there_is_none_it_is_said() {
        // Nothing can be there, whatever the other tests are given meanwhile.
        const IN_FRONT_OF_ALL_MEMORY: *mut u8 = PAGE as *mut u8;
        let at = pages(1);
        let mut out = [0_u8; 4];
        let mut read = |from: *mut u8| {
            let mut words = ReadMemory { at: from as u64, byte_count: 4, out: out.as_mut_ptr() as u64 };
            // SAFETY: the words of the entry, with room for its answer.
            (unsafe { read_memory((&raw mut words).cast()) }, out)
        };
        // SAFETY: the page just made.
        unsafe {
            at.add(PAGE - 4).cast::<[u8; 4]>().write([1, 2, 3, 4]);
            assert_eq!(read(at.add(PAGE - 4)), (KERN_SUCCESS, [1, 2, 3, 4]));
            assert_ne!(read(IN_FRONT_OF_ALL_MEMORY).0, KERN_SUCCESS);
        }
    }
}
