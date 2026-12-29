//! Asynchronous calls. The caller owns a block, which names its call by its address; who
//! answers is a provider, asked to begin, to work, to give the result, to cancel and at last to
//! clean up. All that is known of a call lies here; the block itself keeps only its status.
use super::queue::{Held, Queue, Side};
use crate::xbox_system::codes::{ABORTED, BUFFER_TOO_SMALL, Code, DONE, NOT_SUPPORTED, PENDING, UNEXPECTED, WRONG_ARGUMENT};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// `XAsyncBlock`. The last four words are the runtime's.
#[repr(C)]
pub struct Block {
    pub queue: *const Queue,
    pub context: *mut c_void,
    pub when_done: Option<extern "system" fn(*mut Block)>,
    status: AtomicI32,
    _unused: [u32; 7],
}

/// `XAsyncOp`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Begin,
    Work,
    Result,
    Cancel,
    CleanUp,
}

/// `XAsyncProviderData`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Asked {
    pub block: *mut Block,
    pub byte_count: usize,
    pub buffer: *mut c_void,
    pub context: *mut c_void,
}

pub type ProviderOfTheGame = extern "system" fn(Ask, *const Asked) -> Code;

/// `XAsyncWork`.
pub type WorkOfTheGame = extern "system" fn(*mut Block) -> Code;

pub enum Provider {
    OfTheGame {
        provider: ProviderOfTheGame,
        context: usize,
    },
    /// One function, run on the queue; its code ends the call.
    Work(WorkOfTheGame),
    /// The host knows the end when the call begins.
    Known(Result<Vec<u8>, Code>),
    /// Work of the host's own, run on the queue, and what it gave.
    OfTheHost {
        work: Box<WorkOfTheHost>,
        result: Mutex<Vec<u8>>,
    },
}

pub type WorkOfTheHost = dyn Fn() -> Result<Vec<u8>, Code> + Send + Sync;

struct State {
    status: Code,
    /// What the result takes, once the call is done.
    byte_count: usize,
    is_told: bool,
}

struct Call {
    provider: Provider,
    /// Which function began the call; its result is given only to the matching one.
    identity: usize,
    queue: Arc<Queue>,
    block: usize,
    /// The provider's own block: the caller may free his as soon as he has the result.
    own_block: Box<Block>,
    has_work: AtomicBool,
    state: Mutex<State>,
    told: Condvar,
    held: Mutex<Option<Held>>,
}

// SAFETY: the pointers in the blocks are the game's, handed back to it and not read here.
unsafe impl Send for Call {}
// SAFETY: as above; what changes is behind locks.
unsafe impl Sync for Call {}

static CALLS: LazyLock<Mutex<HashMap<usize, Arc<Call>>>> = LazyLock::new(Mutex::default);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn call_of(block: *const Block) -> Option<Arc<Call>> {
    lock(&CALLS).get(&block.addr()).cloned()
}

impl Call {
    fn ask(&self, ask: Ask, buffer: *mut c_void, byte_count: usize) -> Code {
        match &self.provider {
            Provider::OfTheGame { provider, context } => {
                let block = (&raw const *self.own_block).cast_mut();
                provider(ask, &Asked { block, byte_count, buffer, context: *context as *mut c_void })
            }
            Provider::Work(work) => {
                let own_block = (&raw const *self.own_block).cast_mut();
                match ask {
                    Ask::Begin => schedule(own_block, Duration::ZERO),
                    Ask::Work => {
                        complete(own_block, work(own_block), 0);
                        PENDING
                    }
                    Ask::Result | Ask::Cancel | Ask::CleanUp => DONE,
                }
            }
            Provider::OfTheHost { work, result } => {
                match ask {
                    Ask::Begin => return schedule((&raw const *self.own_block).cast_mut(), Duration::ZERO),
                    Ask::Work => {
                        let (code, byte_count) = work().map_or_else(
                            |code| (code, 0),
                            |bytes| {
                                let byte_count = bytes.len();
                                *lock(result) = bytes;
                                (DONE, byte_count)
                            },
                        );
                        complete((&raw const *self.own_block).cast_mut(), code, byte_count);
                        return PENDING;
                    }
                    Ask::Result => {
                        let result = lock(result);
                        // SAFETY: `result` checked that the buffer has room for what the call said.
                        unsafe { std::ptr::copy_nonoverlapping(result.as_ptr(), buffer.cast(), result.len()) };
                    }
                    Ask::Cancel | Ask::CleanUp => {}
                }
                DONE
            }
            Provider::Known(end) => {
                if let (Ask::Result, Ok(result)) = (ask, end) {
                    // SAFETY: `result` checked that the buffer has room for what the call said.
                    unsafe { std::ptr::copy_nonoverlapping(result.as_ptr(), buffer.cast(), result.len()) };
                }
                DONE
            }
        }
    }

    fn forget(&self) {
        let mut calls = lock(&CALLS);
        let both = [self.block, (&raw const *self.own_block).addr()].map(|at| calls.remove(&at));
        drop(calls);
        // The last of a call asks its provider to clean up, which may begin another call.
        drop(both);
    }

    /// Those who wait go on, and the queue may be over.
    fn tell(&self) {
        lock(&self.state).is_told = true;
        self.told.notify_all();
        drop(lock(&self.held).take());
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        self.ask(Ask::CleanUp, std::ptr::null_mut(), 0);
    }
}

/// # Safety
/// `block` is the caller's, and stays until the call is done and he was told.
pub unsafe fn begin(block: *mut Block, queue: Arc<Queue>, identity: usize, provider: Provider) -> Code {
    if call_of(block).is_some_and(|call| lock(&call.state).status == PENDING) {
        return WRONG_ARGUMENT;
    }
    if let Some(finished) = call_of(block) {
        finished.forget();
    }
    let Some(held) = queue.hold() else { return ABORTED };
    // SAFETY: as the caller says.
    let (context, when_done) = unsafe { ((*block).context, (*block).when_done) };
    let status = || AtomicI32::new(PENDING);
    let own_block = Box::new(Block { queue: Arc::as_ptr(&queue), context, when_done, status: status(), _unused: [0; 7] });
    // SAFETY: as the caller says.
    unsafe { (*block).status.store(PENDING, Ordering::Release) };
    let known = match &provider {
        Provider::Known(end) => Some(end.as_ref().map(Vec::len).map_err(|code| *code)),
        Provider::OfTheGame { .. } | Provider::Work(_) | Provider::OfTheHost { .. } => None,
    };
    let call = Arc::new(Call {
        provider,
        identity,
        queue,
        block: block.addr(),
        has_work: AtomicBool::new(false),
        state: Mutex::new(State { status: PENDING, byte_count: 0, is_told: false }),
        told: Condvar::new(),
        held: Mutex::new(Some(held)),
        own_block,
    });
    let own_block = (&raw const *call.own_block).cast_mut();
    lock(&CALLS).extend([(block.addr(), Arc::clone(&call)), (own_block.addr(), Arc::clone(&call))]);
    let begun = call.ask(Ask::Begin, std::ptr::null_mut(), 0);
    match known {
        Some(Ok(byte_count)) => complete(own_block, DONE, byte_count),
        Some(Err(code)) => complete(own_block, code, 0),
        None if begun < 0 => complete(own_block, begun, 0),
        None => {}
    }
    DONE
}

/// The provider's work is run on the queue, after `delay`.
pub fn schedule(block: *mut Block, delay: Duration) -> Code {
    let Some(call) = call_of(block) else { return WRONG_ARGUMENT };
    let status = lock(&call.state).status;
    if status != PENDING {
        return if status < 0 { status } else { UNEXPECTED };
    }
    if call.has_work.swap(true, Ordering::AcqRel) {
        return UNEXPECTED;
    }
    let queue = Arc::clone(&call.queue);
    let work = move |is_cancelled| {
        call.has_work.store(false, Ordering::Release);
        let own_block = (&raw const *call.own_block).cast_mut();
        if is_cancelled {
            cancel(own_block);
            return complete(own_block, ABORTED, 0);
        }
        let answer = call.ask(Ask::Work, std::ptr::null_mut(), 0);
        if answer != PENDING {
            // Who is done says so by `complete`; then this changes nothing.
            complete(own_block, if answer < 0 { answer } else { UNEXPECTED }, 0);
        }
    };
    queue.submit(Side::Work, delay, Box::new(work)).err().unwrap_or(DONE)
}

/// Only the first end of a call counts.
pub fn complete(block: *mut Block, status: Code, byte_count: usize) {
    let Some(call) = call_of(block).filter(|_| status != PENDING) else { return };
    let byte_count = if status < 0 { 0 } else { byte_count };
    {
        let mut state = lock(&call.state);
        if state.status != PENDING {
            return;
        }
        (state.status, state.byte_count) = (status, byte_count);
        // SAFETY: the caller's block stays until he was told, which comes later.
        unsafe { (*std::ptr::with_exposed_provenance::<Block>(call.block)).status.store(status, Ordering::Release) };
        call.own_block.status.store(status, Ordering::Release);
    }
    if byte_count == 0 {
        call.forget();
    }
    let Some(when_done) = call.own_block.when_done else { return call.tell() };
    let queue = Arc::clone(&call.queue);
    let telling = Arc::clone(&call);
    let tell = move |_| {
        when_done(std::ptr::with_exposed_provenance_mut(telling.block));
        telling.tell();
    };
    if queue.submit(Side::Completion, Duration::ZERO, Box::new(tell)).is_err() {
        crate::refusals::refuse("a completion", "its queue is over");
        call.tell();
    }
}

pub fn cancel(block: *mut Block) {
    if let Some(call) = call_of(block)
        && lock(&call.state).status == PENDING
    {
        call.ask(Ask::Cancel, std::ptr::null_mut(), 0);
    }
}

/// # Safety
/// `block` has been given to `begin`.
unsafe fn status_in(block: *const Block) -> Code {
    // SAFETY: as the caller says.
    unsafe { (*block).status.load(Ordering::Acquire) }
}

/// # Safety
/// `block` has been given to `begin`.
pub unsafe fn status(block: *const Block, waits: bool) -> Code {
    match call_of(block) {
        Some(call) if waits => {
            let state = lock(&call.state);
            call.told.wait_while(state, |state| !state.is_told).unwrap_or_else(PoisonError::into_inner).status
        }
        Some(call) => lock(&call.state).status,
        // SAFETY: as the caller says.
        None => unsafe { status_in(block) },
    }
}

/// # Safety
/// `block` has been given to `begin`.
pub unsafe fn result_byte_count(block: *const Block) -> (Code, usize) {
    match call_of(block) {
        Some(call) => {
            let state = lock(&call.state);
            (state.status, state.byte_count)
        }
        // SAFETY: as the caller says.
        None => (unsafe { status_in(block) }, 0),
    }
}

/// Gives the result, once, and how many bytes it has.
///
/// # Safety
/// `block` has been given to `begin`, and `buffer` has room for `room` bytes or is null.
pub unsafe fn result(block: *const Block, identity: usize, buffer: *mut c_void, room: usize) -> Result<usize, Code> {
    let Some(call) = call_of(block) else {
        // SAFETY: as the caller says.
        let status = unsafe { status_in(block) };
        return if status < 0 { Err(status) } else { Ok(0) };
    };
    let (status, byte_count) = {
        let state = lock(&call.state);
        (state.status, state.byte_count)
    };
    if status == PENDING {
        return Err(PENDING);
    }
    let answer = if status < 0 {
        status
    } else if identity != call.identity || buffer.is_null() {
        WRONG_ARGUMENT
    } else if byte_count == 0 {
        NOT_SUPPORTED
    } else if room < byte_count {
        BUFFER_TOO_SMALL
    } else {
        call.ask(Ask::Result, buffer, room)
    };
    call.forget();
    if answer < 0 { Err(answer) } else { Ok(byte_count) }
}

#[cfg(test)]
mod tests {
    use super::super::queue::Runs;
    use super::*;

    fn block(queue: &Arc<Queue>, context: *mut c_void, when_done: Option<extern "system" fn(*mut Block)>) -> Block {
        Block { queue: Arc::as_ptr(queue), context, when_done, status: AtomicI32::new(0), _unused: [0; 7] }
    }

    /// Notes what it is asked, in the vector its context points to.
    extern "system" fn provider(ask: Ask, asked: *const Asked) -> Code {
        // SAFETY: each test keeps its notes until the call is cleaned up.
        let (asked, notes) = unsafe { (&*asked, &*(*asked).context.cast::<Mutex<Vec<Ask>>>()) };
        lock(notes).push(ask);
        match ask {
            Ask::Begin => schedule(asked.block, Duration::ZERO),
            Ask::Work => {
                complete(asked.block, DONE, 4);
                PENDING
            }
            Ask::Result => {
                // SAFETY: room was made for the four bytes announced.
                unsafe { asked.buffer.cast::<u32>().write(7) };
                DONE
            }
            Ask::Cancel | Ask::CleanUp => DONE,
        }
    }

    fn of_the_game(notes: &Mutex<Vec<Ask>>) -> Provider {
        Provider::OfTheGame { provider, context: (&raw const *notes).expose_provenance() }
    }

    extern "system" fn count(block: *mut Block) {
        // SAFETY: the context of these tests is a counter.
        unsafe { (*(*block).context.cast::<AtomicI32>()).fetch_add(1, Ordering::AcqRel) };
    }

    #[test]
    fn a_call_begins_works_tells_and_gives_its_result_once() {
        let queue = Queue::new(Runs::OnThePool, Runs::WhenAsked);
        let (notes, told, mut number) = (Mutex::default(), AtomicI32::new(0), 0_u32);
        let mut block = block(&queue, (&raw const told).cast_mut().cast(), Some(count));
        let (at, out) = (&raw mut block, (&raw mut number).cast());
        // SAFETY: block, notes and number outlive the call.
        unsafe {
            assert_eq!(begin(at, Arc::clone(&queue), 1, of_the_game(&notes)), DONE);
            assert!(queue.dispatch(Side::Completion, Duration::from_secs(5)));
            assert_eq!((status(at, true), told.load(Ordering::Acquire)), (DONE, 1));
            assert_eq!(result_byte_count(at), (DONE, 4));
            assert_eq!((result(at, 1, out, 4), number), (Ok(4), 7));
            assert_eq!(status(at, true), DONE);
        }
        // The thread that worked may hold the call for a moment longer.
        while lock(&notes).last() != Some(&Ask::CleanUp) {
            std::thread::yield_now();
        }
        assert_eq!(*lock(&notes), [Ask::Begin, Ask::Work, Ask::Result, Ask::CleanUp]);
    }

    #[test]
    fn a_result_is_given_only_to_who_asked_for_it_and_has_room() {
        for (identity, room, expected) in [(2, 4, WRONG_ARGUMENT), (1, 3, BUFFER_TOO_SMALL)] {
            let queue = Queue::new(Runs::AtOnce, Runs::AtOnce);
            let (mut block, mut number) = (block(&queue, std::ptr::null_mut(), None), 0_u32);
            // SAFETY: block and number outlive the call.
            unsafe {
                begin(&raw mut block, queue, 1, Provider::Known(Ok(vec![1, 2, 3, 4])));
                assert_eq!(result(&raw const block, identity, (&raw mut number).cast(), room), Err(expected));
            }
        }
    }

    #[test]
    fn a_queue_that_ends_aborts_the_work_not_yet_done_and_waits_for_it() {
        let queue = Queue::new(Runs::WhenAsked, Runs::AtOnce);
        let (notes, told, over) = (Mutex::default(), AtomicI32::new(0), Arc::new(AtomicBool::new(false)));
        let mut block = block(&queue, (&raw const told).cast_mut().cast(), Some(count));
        let is_over = Arc::clone(&over);
        // SAFETY: block and notes outlive the call.
        unsafe {
            begin(&raw mut block, Arc::clone(&queue), 1, of_the_game(&notes));
            assert_eq!(begin(&raw mut block, Arc::clone(&queue), 1, Provider::Known(Ok(vec![1]))), WRONG_ARGUMENT);
            queue.end(Box::new(move || is_over.store(true, Ordering::Release))).unwrap();
            assert!(!over.load(Ordering::Acquire));
            assert!(queue.dispatch(Side::Work, Duration::ZERO));
            assert_eq!((status(&raw const block, true), told.load(Ordering::Acquire)), (ABORTED, 1));
        }
        assert!(over.load(Ordering::Acquire));
        assert_eq!(*lock(&notes), [Ask::Begin, Ask::Cancel, Ask::CleanUp]);
    }
}
