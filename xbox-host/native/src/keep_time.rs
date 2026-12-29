//! A thread that has to be done in time, told to macOS: it stays on the fast cores and is woken
//! before others.
use mach2::kern_return::KERN_SUCCESS;
use mach2::mach_time::mach_timebase_info;
use mach2::thread_policy::{
    THREAD_TIME_CONSTRAINT_POLICY, THREAD_TIME_CONSTRAINT_POLICY_COUNT, thread_policy_set, thread_time_constraint_policy,
};
use std::ffi::c_void;

/// The game's mixer makes 256 samples of 48000 a second at a time. The two limits are those
/// WinMac was heard to need.
const A_BLOCK: u64 = 5_333_333;
const MOST_WORK: u64 = 4_800_000;
const DONE_WITHIN: u64 = 5_200_000;

/// # Safety
/// Of all threads.
pub unsafe extern "C" fn keep_time(_: *mut c_void) -> i32 {
    // SAFETY: settings of the calling thread.
    unsafe {
        let mut clock = mach_timebase_info { numer: 0, denom: 0 };
        mach_timebase_info(&mut clock);
        let ticks = |nanoseconds: u64| (nanoseconds * u64::from(clock.denom) / u64::from(clock.numer.max(1))) as u32;
        let mut policy = thread_time_constraint_policy {
            period: ticks(A_BLOCK),
            computation: ticks(MOST_WORK),
            constraint: ticks(DONE_WITHIN),
            preemptible: 1,
        };
        let thread = libc::pthread_mach_thread_np(libc::pthread_self());
        let set = thread_policy_set(thread, THREAD_TIME_CONSTRAINT_POLICY, (&raw mut policy).cast(), THREAD_TIME_CONSTRAINT_POLICY_COUNT);
        i32::from(set != KERN_SUCCESS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_may_keep_time() {
        // SAFETY: the entry has no words.
        let kept = std::thread::spawn(|| unsafe { keep_time(std::ptr::null_mut()) });
        assert_eq!(kept.join().unwrap(), 0);
    }
}
