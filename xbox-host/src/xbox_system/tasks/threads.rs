//! Where jobs run: on the system's thread pool, now or after a time.
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::time::Instant;

pub type Job = Box<dyn FnOnce() + Send>;

/// Jobs may block for long, so they run on Windows' own pool, which grows.
#[cfg(windows)]
pub fn start(job: Job) {
    use std::ffi::c_void;
    use windows_sys::Win32::System::Threading::{PTP_CALLBACK_INSTANCE, TrySubmitThreadpoolCallback};

    unsafe extern "system" fn run(_: PTP_CALLBACK_INSTANCE, job: *mut c_void) {
        // SAFETY: the box `start` has given away, once.
        unsafe { Box::from_raw(job.cast::<Job>())() }
    }
    let job = Box::into_raw(Box::new(job));
    // SAFETY: `run` takes the box back.
    if unsafe { TrySubmitThreadpoolCallback(Some(run), job.cast(), std::ptr::null()) } == 0 {
        // SAFETY: nobody else has taken it.
        let job = unsafe { Box::from_raw(job) };
        crate::refusals::refuse("a thread of the system's pool", "the pool takes no more; the job runs where it was given");
        job();
    }
}

#[cfg(not(windows))]
pub fn start(job: Job) {
    std::thread::spawn(job);
}

struct Timed {
    due: Instant,
    job: Job,
}

impl PartialEq for Timed {
    fn eq(&self, other: &Self) -> bool {
        self.due == other.due
    }
}
impl Eq for Timed {}
impl PartialOrd for Timed {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Timed {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.due.cmp(&other.due)
    }
}

#[derive(Default)]
struct Clock {
    waiting: Mutex<BinaryHeap<Reverse<Timed>>>,
    changed: Condvar,
}

impl Clock {
    fn run(&self) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let now = Instant::now();
            let next = waiting.peek().map(|Reverse(next)| next.due);
            waiting = match next {
                Some(due) if due <= now => {
                    if let Some(Reverse(timed)) = waiting.pop() {
                        start(timed.job);
                    }
                    waiting
                }
                Some(due) => self.changed.wait_timeout(waiting, due - now).unwrap_or_else(PoisonError::into_inner).0,
                None => self.changed.wait(waiting).unwrap_or_else(PoisonError::into_inner),
            };
        }
    }
}

/// One thread waits for all of them.
pub fn start_at(due: Instant, job: Job) {
    static CLOCK: OnceLock<&'static Clock> = OnceLock::new();
    let clock = CLOCK.get_or_init(|| {
        let clock: &'static Clock = Box::leak(Box::default());
        std::thread::spawn(|| clock.run());
        clock
    });
    clock.waiting.lock().unwrap_or_else(PoisonError::into_inner).push(Reverse(Timed { due, job }));
    clock.changed.notify_one();
}
