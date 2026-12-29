//! A queue of the game's as an object of ours: the eight methods the game calls on its queues,
//! read at every place of the image that touches one (BASE.md; the eighth, the page mappings,
//! in `page_mappings.rs`). Any other call is told by its
//! slot and ends the run: a wrong answer would be found much later, or by the GPU.

use std::ffi::c_void;
use std::time::Duration;

use super::page_mappings::{self, PagesShown, Pool};
use super::system;
use crate::pass::host::ListObject;
use crate::submission::order::GameQueue;
use crate::submission::owed::Fence;

const SLOT_COUNT: usize = 48;
const SUCCESS: i32 = 0;

/// Bytes from the start of the method table to the methods the game calls.
mod place {
    pub const RELEASE: usize = 0x10;
    pub const SIGNAL: usize = 0x80;
    pub const TIME_FREQUENCY: usize = 0x90;
    pub const SUSPEND: usize = 0xb8;
    pub const RESUME: usize = 0xc0;
    pub const SHOW_PAGES: usize = 0xf8;
    pub const PRESENT: usize = 0x100;
    pub const SUBMIT: usize = 0x118;
}

/// What stands behind the game's queues.
pub trait QueueCalls: Sync {
    fn submit(&self, queue: GameQueue, lists: &[ListObject], frame_token: u64);
    fn signal(&self, queue: GameQueue, fence: Fence, value: u64);
    /// `planes` and `parameters` as the game gives them, readable during the call.
    fn present(&self, queue: GameQueue, plane_count: u32, planes: *const c_void, parameters: *const c_void);
    /// Returns when the GPU has run the frame shown last, or after `at_most`.
    fn the_frame_shown_last_has_run(&self, at_most: Duration);
    /// Ticks a second of the times the lists write.
    fn time_frequency(&self) -> u64;
    /// The console puts the game to sleep and wakes it: no work is under way in between.
    fn suspend(&self);
    fn resume(&self);
    /// From now on the game's addresses show these pages, in this order.
    fn show_pages(&self, queue: GameQueue, pages: &[PagesShown]);
    fn release(&self, queue: GameQueue);
}

type This = *const QueueObject;

#[repr(C)]
pub struct QueueObject {
    methods: &'static [*const c_void; SLOT_COUNT],
    name: GameQueue,
    calls: &'static dyn QueueCalls,
}

// The table holds functions only, and the calls behind it are `Sync`.
unsafe impl Sync for QueueObject {}
unsafe impl Send for QueueObject {}

struct Methods([*const c_void; SLOT_COUNT]);
unsafe impl Sync for Methods {}

static METHODS: Methods = Methods(method_table());

impl QueueObject {
    /// The object lives as long as the process: the game keeps bare pointers to its queues.
    pub fn standing(name: GameQueue, calls: &'static dyn QueueCalls) -> &'static Self {
        Box::leak(Box::new(Self {
            methods: &METHODS.0,
            name,
            calls,
        }))
    }

    pub fn for_the_game(&'static self) -> *const c_void {
        std::ptr::from_ref(self).cast()
    }
}

/// # Safety
/// `this` is a queue object of ours: the game calls only what it was given.
unsafe fn queue(this: This) -> &'static QueueObject {
    unsafe { &*this }
}

unsafe extern "system" fn submit(this: This, count: u32, lists: *const ListObject, frame_token: u64, _flags: u32) {
    let queue = unsafe { queue(this) };
    let lists = if count == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(lists, count as usize) }
    };
    queue.calls.submit(queue.name, lists, frame_token);
}

unsafe extern "system" fn signal(this: This, fence: u64, value: u64) -> i32 {
    let queue = unsafe { queue(this) };
    queue.calls.signal(queue.name, Fence(fence), value);
    SUCCESS
}

unsafe extern "system" fn present(this: This, plane_count: u32, planes: *const c_void, parameters: *const c_void) -> i32 {
    let queue = unsafe { queue(this) };
    queue.calls.present(queue.name, plane_count, planes, parameters);
    SUCCESS
}

unsafe extern "system" fn time_frequency(this: This, ticks_a_second: *mut u64) -> i32 {
    unsafe { *ticks_a_second = queue(this).calls.time_frequency() };
    SUCCESS
}

unsafe extern "system" fn suspend(this: This, _flags: u32) -> i32 {
    unsafe { queue(this) }.calls.suspend();
    SUCCESS
}

unsafe extern "system" fn resume(this: This) -> i32 {
    unsafe { queue(this) }.calls.resume();
    SUCCESS
}

/// The game does not read the answer. Flags other than none were not seen and not read.
unsafe extern "system" fn show_pages(
    this: This,
    batch_count: u32,
    batches: *const c_void,
    pool_address: u64,
    pool_page_count: u32,
    flags: u32,
) -> i32 {
    if flags != 0 {
        system::unknown_argument("queue", "flags of a page mapping", flags.into())
    }
    let queue = unsafe { queue(this) };
    let pool = Pool {
        address: pool_address,
        page_count: pool_page_count,
    };
    // SAFETY: the game's batches, read during its call.
    match unsafe { page_mappings::read(batch_count, batches, pool) } {
        Ok(pages) => queue.calls.show_pages(queue.name, &pages),
        Err(why) => system::unknown_argument("queue", &format!("page mapping ({why:?})"), why.number()),
    }
    SUCCESS
}

unsafe extern "system" fn release(this: This) -> u32 {
    let queue = unsafe { queue(this) };
    queue.calls.release(queue.name);
    0
}

unsafe extern "system" fn unknown<const SLOT: usize>(_: This) {
    system::unknown_method("queue", SLOT * size_of::<*const c_void>())
}

const fn method_table() -> [*const c_void; SLOT_COUNT] {
    macro_rules! unknown_methods {
        ($($slot:literal)*) => { [$(unknown::<$slot> as *const c_void),*] };
    }
    let mut table: [*const c_void; SLOT_COUNT] = unknown_methods!(
        0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23
        24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47
    );
    table[place::RELEASE / 8] = release as *const c_void;
    table[place::SIGNAL / 8] = signal as *const c_void;
    table[place::TIME_FREQUENCY / 8] = time_frequency as *const c_void;
    table[place::SUSPEND / 8] = suspend as *const c_void;
    table[place::RESUME / 8] = resume as *const c_void;
    table[place::SHOW_PAGES / 8] = show_pages as *const c_void;
    table[place::PRESENT / 8] = present as *const c_void;
    table[place::SUBMIT / 8] = submit as *const c_void;
    table
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Heard(Mutex<Vec<String>>);

    impl Heard {
        fn hear(&self, call: String) {
            self.0.lock().expect("not poisoned").push(call);
        }
    }

    impl QueueCalls for Heard {
        fn the_frame_shown_last_has_run(&self, _: Duration) {}
        fn submit(&self, queue: GameQueue, lists: &[ListObject], frame_token: u64) {
            let lists: Vec<usize> = lists.iter().map(|list| list.0).collect();
            self.hear(format!("submit {} {lists:?} {frame_token}", queue.0));
        }
        fn signal(&self, queue: GameQueue, fence: Fence, value: u64) {
            self.hear(format!("signal {} {} {value}", queue.0, fence.0));
        }
        fn present(&self, queue: GameQueue, plane_count: u32, _: *const c_void, _: *const c_void) {
            self.hear(format!("present {} {plane_count}", queue.0));
        }
        fn time_frequency(&self) -> u64 {
            100_000_000
        }
        fn suspend(&self) {
            self.hear("suspend".into());
        }
        fn resume(&self) {
            self.hear("resume".into());
        }
        fn show_pages(&self, queue: GameQueue, pages: &[PagesShown]) {
            self.hear(format!("pages {} {pages:x?}", queue.0));
        }
        fn release(&self, queue: GameQueue) {
            self.hear(format!("release {}", queue.0));
        }
    }

    /// The method the game would reach: object, table, byte offset.
    unsafe fn method<F: Copy>(object: *const c_void, byte_offset: usize) -> F {
        unsafe {
            let table = *object.cast::<*const u8>();
            table.add(byte_offset).cast::<F>().read()
        }
    }

    #[test]
    fn the_game_reaches_each_method_at_its_place() {
        let heard: &'static Heard = Box::leak(Box::default());
        let object = QueueObject::standing(GameQueue(3), heard).for_the_game();
        let lists = [ListObject(0x10), ListObject(0x20)];
        let mut ticks = 0_u64;
        unsafe {
            type Submit = unsafe extern "system" fn(*const c_void, u32, *const ListObject, u64, u32);
            method::<Submit>(object, 0x118)(object, 2, lists.as_ptr(), 7, 3);
            method::<Submit>(object, 0x118)(object, 0, std::ptr::null(), 7, 3);
            method::<unsafe extern "system" fn(*const c_void, u64, u64) -> i32>(object, 0x80)(object, 5, 6);
            type Present = unsafe extern "system" fn(*const c_void, u32, *const c_void, *const c_void) -> i32;
            method::<Present>(object, 0x100)(object, 1, std::ptr::null(), std::ptr::null());
            method::<unsafe extern "system" fn(*const c_void, *mut u64) -> i32>(object, 0x90)(object, &mut ticks);
            method::<unsafe extern "system" fn(*const c_void, u32) -> i32>(object, 0xb8)(object, 0);
            method::<unsafe extern "system" fn(*const c_void) -> i32>(object, 0xc0)(object);
            method::<unsafe extern "system" fn(*const c_void) -> u32>(object, 0x10)(object);
            // One batch of one range: a page of the pool. Twelve and 24 bytes, as the game writes them.
            let range = [1_u32, 2, 1];
            let batch = [0x9000_0000_u64, 1, range.as_ptr() as u64];
            type ShowPages = unsafe extern "system" fn(*const c_void, u32, *const c_void, u64, u32, u32) -> i32;
            method::<ShowPages>(object, 0xf8)(object, 1, batch.as_ptr().cast(), 0x4000_0000, 8, 0);
        }
        assert_eq!(ticks, 100_000_000);
        let heard = heard.0.lock().expect("not poisoned");
        let expected = [
            "submit 3 [16, 32] 7",
            "submit 3 [] 7",
            "signal 3 5 6",
            "present 3 1",
            "suspend",
            "resume",
            "release 3",
            "pages 3 [PagesShown { at: 90000000, byte_count: 10000, pages_at: Some(40020000) }]",
        ];
        assert_eq!(*heard, expected);
    }

    #[test]
    fn every_slot_has_a_method() {
        assert!(METHODS.0.iter().all(|method| !method.is_null()));
    }
}
