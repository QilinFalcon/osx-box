    // The title runs on stacks of its own, so the end is that of the mapped memory, not the thread's record of it.
    thread_local! {
        static STACK: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
    }
    let here = stack as u64;
    let (mut low, mut top) = STACK.get();
    if here < low || here >= top {
        (low, top) = (here, here);
        #[cfg(windows)]
        // SAFETY: a plain query into a zeroed record.
        unsafe {
            use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
            let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            if VirtualQuery(stack.cast(), &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) != 0 {
                (low, top) = (info.BaseAddress as u64, info.BaseAddress as u64 + info.RegionSize as u64);
            }
        }
        STACK.set((low, top));
    }
