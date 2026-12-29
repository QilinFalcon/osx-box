//! The interface of task queues and asynchronous calls, as the game calls it.
use super::calls::{self, Block, Provider, ProviderOfTheGame, WorkOfTheGame};
use super::queue::{Port, Queue, Runs, Side};
use crate::xbox_system::answers::{Object, give, interface};
use crate::xbox_system::codes::{Code, DONE, WRONG_ARGUMENT};
use std::ffi::{c_char, c_void};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// A handle is a queue counted once more.
type Handle = *const Queue;
type Callback = extern "system" fn(*mut c_void, bool);
type CallbackWhenOver = extern "system" fn(*mut c_void);

interface!(TASKS, {
    0x18 => status, 0x20 => result_byte_count, 0x28 => cancel, 0x30 => run,
    0x38 => begin, 0x48 => schedule, 0x50 => complete, 0x58 => result,
    0x60 => create, 0x68 => create_of_ports, 0x70 => port, 0x78 => duplicate,
    0x80 => dispatch, 0x88 => close, 0x90 => submit, 0x98 => submit_later,
    0xB0 => end, 0xC8 => queue_of_the_process, 0xE8 => is_about_to_be_used,
});

/// # Safety
/// `handle` is null or one that was given and not closed.
unsafe fn queue(handle: Handle) -> Option<Arc<Queue>> {
    // SAFETY: as the caller says; the count taken here is the one the result owns.
    (!handle.is_null()).then(|| unsafe {
        Arc::increment_strong_count(handle);
        Arc::from_raw(handle)
    })
}

/// The queue for calls that name none.
fn default_queue() -> &'static Arc<Queue> {
    static QUEUE: OnceLock<Arc<Queue>> = OnceLock::new();
    QUEUE.get_or_init(|| Queue::new(Runs::OnThePool, Runs::OnThePool))
}

/// # Safety
/// `block` is a caller's block with a queue's handle or none.
pub unsafe fn queue_of_a_call(block: *const Block) -> Option<Arc<Queue>> {
    // SAFETY: as the caller says.
    let block = unsafe { block.as_ref()? };
    // SAFETY: as above.
    Some(unsafe { queue(block.queue) }.unwrap_or_else(|| Arc::clone(default_queue())))
}

fn milliseconds(count: u32) -> Duration {
    Duration::from_millis(count.into())
}

fn code(result: Result<(), Code>) -> Code {
    result.err().unwrap_or(DONE)
}

extern "system" fn is_about_to_be_used(_: *const Object) {}

/// `XAsyncGetStatus`.
unsafe extern "system" fn status(_: *const Object, block: *mut Block, waits: bool) -> Code {
    // SAFETY: the game asks about calls it has begun.
    unsafe { calls::status(block, waits) }
}

/// `XAsyncGetResultSize`.
unsafe extern "system" fn result_byte_count(_: *const Object, block: *mut Block, out: *mut usize) -> Code {
    // SAFETY: the game asks about calls it has begun.
    let (status, byte_count) = unsafe { calls::result_byte_count(block) };
    // SAFETY: the game's variable.
    let given = unsafe { give(out, byte_count) };
    if given == DONE { status } else { given }
}

/// `XAsyncCancel`.
extern "system" fn cancel(_: *const Object, block: *mut Block) {
    calls::cancel(block);
}

unsafe fn begin_of_the_game(block: *mut Block, identity: *const c_void, provider: Provider) -> Code {
    // SAFETY: the game's block, which stays until the call is done.
    unsafe {
        match queue_of_a_call(block) {
            Some(queue) => calls::begin(block, queue, identity.addr(), provider),
            None => WRONG_ARGUMENT,
        }
    }
}

/// `XAsyncRun`.
unsafe extern "system" fn run(_: *const Object, block: *mut Block, work: WorkOfTheGame) -> Code {
    // SAFETY: as `begin_of_the_game`.
    unsafe { begin_of_the_game(block, run as *const c_void, Provider::Work(work)) }
}

/// `XAsyncBegin`.
unsafe extern "system" fn begin(
    _: *const Object,
    block: *mut Block,
    context: *mut c_void,
    identity: *const c_void,
    _name: *const c_char,
    provider: ProviderOfTheGame,
) -> Code {
    // SAFETY: as `begin_of_the_game`.
    unsafe { begin_of_the_game(block, identity, Provider::OfTheGame { provider, context: context.expose_provenance() }) }
}

/// `XAsyncSchedule`.
extern "system" fn schedule(_: *const Object, block: *mut Block, delay: u32) -> Code {
    calls::schedule(block, milliseconds(delay))
}

/// `XAsyncComplete`.
extern "system" fn complete(_: *const Object, block: *mut Block, status: Code, byte_count: usize) {
    calls::complete(block, status, byte_count);
}

/// `XAsyncGetResult`.
unsafe extern "system" fn result(
    _: *const Object,
    block: *mut Block,
    identity: *const c_void,
    room: usize,
    buffer: *mut c_void,
    used: *mut usize,
) -> Code {
    // SAFETY: the game's buffer and variable.
    unsafe {
        match calls::result(block, identity.addr(), buffer, room) {
            Ok(byte_count) => {
                if !used.is_null() {
                    used.write(byte_count);
                }
                DONE
            }
            Err(code) => code,
        }
    }
}

/// `XTaskQueueCreate`.
unsafe extern "system" fn create(_: *const Object, work: u32, completion: u32, out: *mut Handle) -> Code {
    let (Some(work), Some(completion)) = (Runs::from_number(work), Runs::from_number(completion)) else { return WRONG_ARGUMENT };
    // SAFETY: the game's variable.
    unsafe { give(out, Arc::into_raw(Queue::new(work, completion))) }
}

/// `XTaskQueueCreateComposite`. A port's handle lies in the queue it came from.
unsafe extern "system" fn create_of_ports(
    _: *const Object,
    work: *const Arc<Port>,
    completion: *const Arc<Port>,
    out: *mut Handle,
) -> Code {
    // SAFETY: handles of ports of queues that are still open.
    let (Some(work), Some(completion)) = (unsafe { work.as_ref() }, unsafe { completion.as_ref() }) else { return WRONG_ARGUMENT };
    // SAFETY: the game's variable.
    unsafe { give(out, Arc::into_raw(Queue::of_ports(Arc::clone(work), Arc::clone(completion)))) }
}

/// `XTaskQueueGetPort`.
unsafe extern "system" fn port(_: *const Object, handle: Handle, side: u32, out: *mut *const Arc<Port>) -> Code {
    // SAFETY: a handle of the game, and its variable.
    unsafe {
        match (handle.as_ref(), Side::from_number(side)) {
            (Some(queue), Some(side)) => give(out, queue.port(side)),
            _ => WRONG_ARGUMENT,
        }
    }
}

/// `XTaskQueueDuplicateHandle`.
unsafe extern "system" fn duplicate(_: *const Object, handle: Handle, out: *mut Handle) -> Code {
    // SAFETY: a handle of the game, and its variable.
    unsafe {
        match queue(handle) {
            Some(queue) if !out.is_null() => give(out, Arc::into_raw(queue)),
            _ => WRONG_ARGUMENT,
        }
    }
}

/// `XTaskQueueDispatch`.
unsafe extern "system" fn dispatch(_: *const Object, handle: Handle, side: u32, at_most: u32) -> bool {
    // SAFETY: a handle of the game; the queue is held while its items run.
    let queue = unsafe { queue(handle) };
    queue.zip(Side::from_number(side)).is_some_and(|(queue, side)| queue.dispatch(side, milliseconds(at_most)))
}

/// `XTaskQueueCloseHandle`.
unsafe extern "system" fn close(_: *const Object, handle: Handle) {
    if !handle.is_null() {
        // SAFETY: the game gives this handle back; its count goes with it.
        drop(unsafe { Arc::from_raw(handle) });
    }
}

/// `XTaskQueueSubmitCallback`.
unsafe extern "system" fn submit(this: *const Object, handle: Handle, side: u32, context: *mut c_void, callback: Callback) -> Code {
    // SAFETY: as the game calls either.
    unsafe { submit_later(this, handle, side, 0, context, callback) }
}

/// `XTaskQueueSubmitDelayedCallback`.
unsafe extern "system" fn submit_later(
    _: *const Object,
    handle: Handle,
    side: u32,
    delay: u32,
    context: *mut c_void,
    callback: Callback,
) -> Code {
    // SAFETY: a handle of the game.
    let (Some(queue), Some(side)) = (unsafe { queue(handle) }, Side::from_number(side)) else { return WRONG_ARGUMENT };
    let context = context.expose_provenance();
    let task = move |is_cancelled| callback(std::ptr::with_exposed_provenance_mut(context), is_cancelled);
    code(queue.submit(side, milliseconds(delay), Box::new(task)))
}

/// `XTaskQueueTerminate`.
unsafe extern "system" fn end(
    _: *const Object,
    handle: Handle,
    waits: bool,
    context: *mut c_void,
    callback: Option<CallbackWhenOver>,
) -> Code {
    // SAFETY: a handle of the game.
    let Some(queue) = (unsafe { queue(handle) }) else { return WRONG_ARGUMENT };
    let context = context.expose_provenance();
    let when_over = move || {
        if let Some(callback) = callback {
            callback(std::ptr::with_exposed_provenance_mut(context));
        }
    };
    let ended = queue.end(Box::new(when_over));
    if waits && ended.is_ok() {
        queue.wait_until_over();
    }
    code(ended)
}

/// `XTaskQueueGetCurrentProcessTaskQueue`.
unsafe extern "system" fn queue_of_the_process(_: *const Object, out: *mut Handle) -> bool {
    // SAFETY: the game's variable.
    unsafe { give(out, Arc::into_raw(Arc::clone(default_queue()))) == DONE }
}
