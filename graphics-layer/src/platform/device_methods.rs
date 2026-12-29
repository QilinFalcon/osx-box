//! What the game's device answers for the methods that hand out the platform's objects: the
//! queues, the fence, the lists with the memory they record into, and the frame event. The
//! device is the layer's own object (`device.rs`), and these stand in its table with the others.
//!
//! Read at every place of the image that takes the address of the device or of one of the
//! interface names these calls are made with (one build; nothing watched in the running game):
//!
//! | Method | Called with | Where |
//! |---|---|---|
//! | +0x40 | a queue's description, the name, where the queue goes | start-up: the graphics queue (kind 0). The function that tells the device of the page pool: a queue for copies (kind 3) |
//! | +0x180 | the same shape | start-up: four compute queues (kind 2) |
//! | +0x120 | value 0, flags 1, the name, where the fence goes | one place |
//! | +0x48 | a kind, the name, where it goes | start-up, the lists of a context, a holder of four |
//! | +0x248 | a list's description, its command memory, no pipeline, the name, where it goes | start-up twice, and one function for all lists of the contexts |
//! | +0x270 | no output, microseconds from a table of the game's (8,333 to 66,667), a period, flags 0 | when the game sets its frame rate |
//! | +0x278 | kind 0 or 2, an offset, nothing, flags 0 | with it, at start-up and after a resume |
//! | +0x280 | kind, milliseconds, nothing, flags, where the token stands | the submit thread: kind 0 without waiting (flags 2) for a new frame, kind 2 without end before a present; one more place, kind 0 without end |
//! | +0x288 | a token, kinds, room for six records | once a frame; the records are read only if any are given |
//!
//! Every call but the wait must not fail: the game stops at a negative answer. It asks no made
//! object for another interface and gives none a name. +0x60, the list of the PC's shape, is
//! called nowhere: here it ends the run, since a list that is not ours must not exist.
//!
//! **The frame event.** A wait of kind 0 takes the next event and its token, and sleeps until
//! the event or for the time given, whichever is shorter: the submit thread asks without
//! waiting and then waits, by the token, in front of the present (kind 2). What the console
//! answers where the time ran out first is not known; the game reads only the sign, so the
//! answer here is success. The offsets the game schedules its events at are not modelled: an
//! event comes with every interval.
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use super::command_memory_object::CommandMemoryObject;
use super::fence_object::FenceObject;
use super::frame_event::FrameEvents;
use super::list_object::{GameList, ListCalls};
use super::queue_object::{QueueCalls, QueueObject};
use super::system;
use crate::submission::order::GameQueue;

const SUCCESS: i32 = 0;

/// Bytes from the start of the device's method table.
pub mod place {
    pub const GRAPHICS_QUEUE: usize = 0x40;
    pub const COMMAND_MEMORY: usize = 0x48;
    pub const LIST_OF_ANOTHER_SHAPE: usize = 0x60;
    pub const FENCE: usize = 0x120;
    pub const COMPUTE_QUEUE: usize = 0x180;
    pub const LIST: usize = 0x248;
    pub const FRAME_INTERVAL: usize = 0x270;
    pub const SCHEDULE_FRAME_EVENTS: usize = 0x278;
    pub const WAIT_FOR_A_FRAME_EVENT: usize = 0x280;
    pub const FRAME_STATISTICS: usize = 0x288;
}

/// The kinds of queue the game makes, as its descriptions number them.
const QUEUE_KINDS: [u32; 3] = [0, 2, 3];
/// The kinds of frame event the game waits for: the start of a new frame, and the one in
/// front of a present.
const NEW_FRAME: u32 = 0;
const BEFORE_A_PRESENT: u32 = 2;
/// How long a present waits at most for the GPU to run the frame before. One it does not run
/// has an error, which stops the layer elsewhere.
const LONGEST_WAIT_FOR_A_FRAME: Duration = Duration::from_secs(1);

/// What stands behind the objects the device hands out.
#[derive(Clone, Copy)]
pub struct BehindTheDevice {
    pub queues: &'static dyn QueueCalls,
    pub lists: &'static dyn ListCalls,
}

struct Standing {
    behind: BehindTheDevice,
    queues_made: AtomicU64,
    frames: Mutex<FrameEvents>,
    started: Instant,
}

/// One device a process, as on the console.
static STANDING: OnceLock<Standing> = OnceLock::new();

/// From now on the methods below answer. False if they already do, with what was given first.
pub fn stand_behind(behind: BehindTheDevice) -> bool {
    let standing = Standing {
        behind,
        queues_made: AtomicU64::new(0),
        frames: Mutex::default(),
        started: Instant::now(),
    };
    STANDING.set(standing).is_ok()
}

/// The methods stand in the device's table only after `stand_behind`.
fn standing() -> &'static Standing {
    STANDING
        .get()
        .expect("the device's methods are installed after what stands behind them")
}

/// The device is the host's and is not read.
type This = *const c_void;

/// # Safety
/// `out` is where the game wants the address of what it asked for.
unsafe fn hand_out(out: *mut *const c_void, object: *const c_void) -> i32 {
    if out.is_null() {
        system::unknown_argument("device", "place for the object", 0)
    }
    // SAFETY: as the caller says.
    unsafe { out.write_unaligned(object) };
    SUCCESS
}

/// +0x40 and +0x180. The queues are told apart by the order they are made in; of the
/// description only the kind is read, to end the run at one the game was not seen to make.
unsafe extern "system" fn queue(_: This, description: *const u32, _name: *const c_void, out: *mut *const c_void) -> i32 {
    // SAFETY: the game gives four words at every call.
    let kind = unsafe { description.read_unaligned() };
    if !QUEUE_KINDS.contains(&kind) {
        system::unknown_argument("device", "kind of queue", kind.into())
    }
    let standing = standing();
    let name = GameQueue(standing.queues_made.fetch_add(1, Ordering::Relaxed));
    // SAFETY: the game's place for the queue.
    unsafe { hand_out(out, QueueObject::standing(name, standing.behind.queues).for_the_game()) }
}

unsafe extern "system" fn fence(_: This, value: u64, flags: u32, _name: *const c_void, out: *mut *const c_void) -> i32 {
    let fence = FenceObject::standing(value, flags).for_the_game();
    // SAFETY: the game's place for the fence.
    unsafe { hand_out(out, fence.0 as *const c_void) }
}

unsafe extern "system" fn command_memory(_: This, _kind: u32, _name: *const c_void, out: *mut *const c_void) -> i32 {
    // SAFETY: the game's place for it.
    unsafe { hand_out(out, CommandMemoryObject::standing().for_the_game()) }
}

unsafe extern "system" fn list(
    _: This,
    _description: *const u32,
    _command_memory: *const c_void,
    _pipeline: *const c_void,
    _name: *const c_void,
    out: *mut *const c_void,
) -> i32 {
    let list = GameList::standing(standing().behind.lists);
    // SAFETY: the game's place for the list.
    unsafe { hand_out(out, list.0 as *const c_void) }
}

unsafe extern "system" fn list_of_another_shape(_: This) -> i32 {
    system::unknown_method("device", place::LIST_OF_ANOTHER_SHAPE)
}

fn frames() -> std::sync::MutexGuard<'static, FrameEvents> {
    standing().frames.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> Duration {
    standing().started.elapsed()
}

/// The pace the game asks its frame events at; nothing before the device's methods stand.
pub fn report_of_the_frame_events() -> Option<crate::report::StageReport> {
    let standing = STANDING.get()?;
    let frames = standing.frames.lock().unwrap_or_else(PoisonError::into_inner);
    Some(crate::report::StageReport {
        name: "frame events of the game".to_string(),
        counts: frames.rows(),
        first_difference: None,
    })
}

unsafe extern "system" fn frame_interval(_: This, _output: *const c_void, microseconds: u32, _period: u32, _flags: u32) -> i32 {
    if microseconds == 0 {
        system::unknown_argument("device", "frame interval", 0)
    }
    frames().set_interval(Duration::from_micros(microseconds.into()));
    SUCCESS
}

unsafe extern "system" fn schedule_frame_events(_: This, _kind: u32, _offset: u32, _list: *const c_void, _flags: u32) -> i32 {
    SUCCESS
}

/// How long the game's thread sleeps in a wait, and the token it is given, if any.
fn frame_wait(events: &mut FrameEvents, kind: u32, token: u64, at_most: Duration, now: Duration) -> Option<(Duration, Option<u64>)> {
    match kind {
        NEW_FRAME => {
            let event = events.next(now);
            Some((event.wait.min(at_most), Some(event.token)))
        }
        BEFORE_A_PRESENT => Some((events.time_until(token, now).min(at_most), None)),
        _ => None,
    }
}

unsafe extern "system" fn wait_for_a_frame_event(
    _: This,
    kind: u32,
    milliseconds: u32,
    _list: *const c_void,
    _flags: u32,
    token: *mut u64,
) -> i32 {
    if token.is_null() {
        system::unknown_argument("device", "place of the frame token", 0)
    }
    // SAFETY: the game's word for the token, read and written during the call.
    let asked_with = unsafe { token.read_unaligned() };
    let at_most = Duration::from_millis(milliseconds.into());
    let Some((sleep, given)) = frame_wait(&mut frames(), kind, asked_with, at_most, now()) else {
        system::unknown_argument("device", "kind of frame event", kind.into())
    };
    std::thread::sleep(sleep);
    // One frame is on the GPU and one is made for it: the game is held here, where it waits by
    // itself and holds no lock, and not by the display.
    if kind == BEFORE_A_PRESENT {
        standing().behind.queues.the_frame_shown_last_has_run(at_most.min(LONGEST_WAIT_FOR_A_FRAME));
    }
    if let Some(given) = given {
        // SAFETY: as above.
        unsafe { token.write_unaligned(given) };
    }
    SUCCESS
}

/// The layer keeps no statistics of its frames: none are given, and the game reads none.
unsafe extern "system" fn frame_statistics(_: This, _token: u64, _kinds: u32, count: *mut u32, _records: *mut c_void) -> i32 {
    if !count.is_null() {
        // SAFETY: the game's word for how many records it has room for and was given.
        unsafe { count.write_unaligned(0) };
    }
    SUCCESS
}

/// Every method of the device that is the layer's, by its place in the table. All of them
/// stand there or none: a fence of ours is only good if every queue and every list is ours.
pub fn methods() -> [(usize, *const c_void); 10] {
    [
        (place::GRAPHICS_QUEUE, queue as *const c_void),
        (place::COMMAND_MEMORY, command_memory as *const c_void),
        (place::LIST_OF_ANOTHER_SHAPE, list_of_another_shape as *const c_void),
        (place::FENCE, fence as *const c_void),
        (place::COMPUTE_QUEUE, queue as *const c_void),
        (place::LIST, list as *const c_void),
        (place::FRAME_INTERVAL, frame_interval as *const c_void),
        (place::SCHEDULE_FRAME_EVENTS, schedule_frame_events as *const c_void),
        (place::WAIT_FOR_A_FRAME_EVENT, wait_for_a_frame_event as *const c_void),
        (place::FRAME_STATISTICS, frame_statistics as *const c_void),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::host::ListObject;
    use crate::submission::owed::Fence;
    use crate::submission::value_wait::{ValueWait, ValueWrite};
    use std::sync::Mutex;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[derive(Default)]
    struct Heard(Mutex<Vec<String>>);

    impl Heard {
        fn hear(&self, said: String) {
            self.0.lock().expect("not poisoned").push(said);
        }
    }

    impl QueueCalls for Heard {
        fn the_frame_shown_last_has_run(&self, _: Duration) {}
        fn submit(&self, _: GameQueue, _: &[ListObject], _: u64) {}
        fn signal(&self, queue: GameQueue, _: Fence, value: u64) {
            self.hear(format!("queue {} signals {value}", queue.0));
        }
        fn present(&self, _: GameQueue, _: u32, _: *const c_void, _: *const c_void) {}
        fn time_frequency(&self) -> u64 {
            1
        }
        fn suspend(&self) {}
        fn resume(&self) {}
        fn show_pages(&self, _: GameQueue, _: &[crate::platform::page_mappings::PagesShown]) {}
        fn release(&self, _: GameQueue) {}
    }

    impl ListCalls for Heard {
        fn order_is_asked(&self, _: ListObject) {}
        fn copy_bytes(&self, _: ListObject, _: u64, _: u64, _: u64) {}
        fn queries(&self, _: ListObject, _: crate::pass::counted_queries::AskedOfQueries) {}
        fn begun_anew(&self, _: ListObject) {
            self.hear("a list begun anew".into());
        }
        fn closed(&self, _: ListObject) {}
        fn wait(&self, _: ListObject, _: ValueWait) {}
        fn write(&self, _: ListObject, _: ValueWrite) {}
    }

    static HEARD: Heard = Heard(Mutex::new(Vec::new()));

    /// The one device of the test process; each test hears only what it said itself.
    fn device() -> This {
        stand_behind(BehindTheDevice {
            queues: &HEARD,
            lists: &HEARD,
        });
        std::ptr::null()
    }

    /// The method of an object of ours at `place`, as the game calls it.
    unsafe fn method<F: Copy>(object: *const c_void, place: usize) -> F {
        unsafe {
            let table = object.cast::<*const *const c_void>().read();
            std::mem::transmute_copy(&table.add(place / 8).read())
        }
    }

    #[test]
    fn the_objects_handed_out_are_the_layers_and_reach_what_stands_behind_the_device() {
        let device = device();
        let (mut first, mut second, mut fence_made, mut memory, mut list_made) = (
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
        );
        let graphics = [0u32, 0, 0, 1];
        let compute = [2u32, 0, 1, 0];
        unsafe {
            assert_eq!(queue(device, graphics.as_ptr(), std::ptr::null(), &mut first), SUCCESS);
            assert_eq!(queue(device, compute.as_ptr(), std::ptr::null(), &mut second), SUCCESS);
            assert_eq!(fence(device, 5, 1, std::ptr::null(), &mut fence_made), SUCCESS);
            assert_eq!(command_memory(device, 2, std::ptr::null(), &mut memory), SUCCESS);
            assert_eq!(
                list(device, compute.as_ptr(), memory, std::ptr::null(), std::ptr::null(), &mut list_made),
                SUCCESS
            );

            type Signal = unsafe extern "system" fn(*const c_void, u64, u64) -> i32;
            method::<Signal>(second, 0x80)(second, fence_made as u64, 9);
            type Value = unsafe extern "system" fn(*const c_void) -> u64;
            assert_eq!(method::<Value>(fence_made, 0x40)(fence_made), 5);
            type BeginAnew = unsafe extern "system" fn(*const c_void, usize, usize, u32) -> i32;
            assert_eq!(method::<BeginAnew>(list_made, 0x458)(list_made, memory as usize, 0, 0), SUCCESS);
        }
        assert_ne!(first, second);
        let heard = HEARD.0.lock().expect("not poisoned");
        // Queues are named in the order they are made; another test may have made some.
        assert!(
            heard.iter().any(|said| said.starts_with("queue ") && said.ends_with(" signals 9")),
            "{heard:?}"
        );
        assert!(heard.contains(&"a list begun anew".to_string()));
    }

    #[test]
    fn a_new_frame_is_asked_for_without_waiting_and_waited_for_in_front_of_its_present() {
        let mut events = FrameEvents::default();
        events.set_interval(MS(33));
        let no_wait = MS(0);
        let without_end = MS(u64::from(u32::MAX));
        assert_eq!(frame_wait(&mut events, NEW_FRAME, 0, no_wait, MS(1000)), Some((MS(0), Some(1))));
        assert_eq!(frame_wait(&mut events, NEW_FRAME, 0, no_wait, MS(1010)), Some((MS(0), Some(2))));
        // The second frame's event is 33 ms after the first: its present waits for the rest.
        assert_eq!(
            frame_wait(&mut events, BEFORE_A_PRESENT, 2, without_end, MS(1020)),
            Some((MS(13), None))
        );
        assert_eq!(
            frame_wait(&mut events, BEFORE_A_PRESENT, 1, without_end, MS(1020)),
            Some((MS(0), None))
        );
        // Asked without end, a new frame is waited for in the call.
        assert_eq!(
            frame_wait(&mut events, NEW_FRAME, 0, without_end, MS(1040)),
            Some((MS(26), Some(3)))
        );
        assert_eq!(frame_wait(&mut events, 1, 0, without_end, MS(1040)), None);
    }

    #[test]
    fn the_token_of_a_new_frame_is_written_and_no_statistics_are_given() {
        let device = device();
        let mut token = 0u64;
        let mut count = 6u32;
        unsafe {
            assert_eq!(frame_interval(device, std::ptr::null(), 8_333, 3, 0), SUCCESS);
            assert_eq!(schedule_frame_events(device, 2, 0, std::ptr::null(), 0), SUCCESS);
            assert_eq!(
                wait_for_a_frame_event(device, NEW_FRAME, 0, std::ptr::null(), 2, &mut token),
                SUCCESS
            );
            assert_ne!(token, 0);
            let before = token;
            assert_eq!(
                wait_for_a_frame_event(device, BEFORE_A_PRESENT, 1, std::ptr::null(), 0, &mut token),
                SUCCESS
            );
            assert_eq!(token, before, "a wait in front of a present leaves the token");
            assert_eq!(frame_statistics(device, token, 0x11100, &mut count, std::ptr::null_mut()), SUCCESS);
        }
        assert_eq!(count, 0);
    }

    #[test]
    fn every_method_has_its_own_place_on_a_boundary_of_the_table() {
        let methods = methods();
        for (index, (place, method)) in methods.iter().enumerate() {
            assert!(place % 8 == 0 && !method.is_null());
            assert!(methods[..index].iter().all(|(before, _)| before != place));
        }
    }
}
