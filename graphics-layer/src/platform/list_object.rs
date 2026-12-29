//! A command list of the game's as an object of ours.
//!
//! The layer records the game's work where the game's own functions ask for it, from what
//! the context holds. Some of those functions are not run at all then (copies); others still
//! run, for the game's own books, and go on to ask their list (draws the layer does not
//! take, the flushes of state, clears, the builds of ray structures). So what arrives here
//! is, method by method (`BASE.md`, "The methods of a list", has every caller):
//!
//! - a list's life, and the values lists of different queues wait for and write: answered;
//! - a copy of bytes between two addresses, which no function of sga's stands around, and
//!   a copy of bytes between two buffers the device made, which the game's builds of ray
//!   structures ask for behind a build (the size a structure can be packed to, from the
//!   buffer the build wrote it into to the structure's own): answered here, by whoever
//!   stands behind the lists. The game's own copies between buffers never arrive, its
//!   copy function is answered whole;
//! - state and hints: nothing to do, the layer reads state from the context when it records;
//! - barriers: told on, without what they name. A list of the layer's waits for all work
//!   before it, and inside a run of dispatches a barrier says that the ones after it wait;
//! - clears: nothing to do, the layer puts its pass where the game's function returns;
//! - the begin, the end and the resolve of queries, which the game's three functions pass on
//!   with the heap and the slot they chose: answered here in the same way;
//! - every other piece of work (a draw, a dispatch, a copy): the run ends by its place,
//!   since some function of the game's was then not answered.
use std::ffi::c_void;

use super::resource_object;
use super::system;
use crate::pass::bound::ResourceObject;
use crate::pass::counted_queries::{AskedOfQueries, QueryOfAHeap, Resolve};
use crate::pass::host::ListObject;
use crate::submission::value_wait::{Comparison, ValuePlace, ValueSize, ValueWait, ValueWrite, WrittenValue};

const SLOT_COUNT: usize = 160;
const SUCCESS: i32 = 0;
/// The game reads and writes fields of the console's list: where it may write commands itself
/// (+0x18 up to +0x28 and +0x30; all zero is no room, so it never does), and a copy of the
/// pipeline (+0x544, 32 bytes).
const FIELDS_BYTE_COUNT: usize = 0x800;

/// Bytes from the start of the method table.
mod place {
    pub const ADD_REFERENCE: usize = 0x08;
    pub const RELEASE: usize = 0x10;
    pub const CLOSE: usize = 0x48;
    pub const WRITE_FOUR_BYTES: usize = 0x238;
    pub const WRITE_EIGHT_BYTES: usize = 0x240;
    pub const WAIT_FOR_FOUR_BYTES: usize = 0x248;
    pub const WAIT_FOR_EIGHT_BYTES: usize = 0x250;
    pub const BEGIN_ANEW: usize = 0x458;

    pub const COPY_BYTES: usize = 0x1f0;
    pub const COPY_BETWEEN_BUFFERS: usize = 0x78;
    pub const QUERY_BEGINS: usize = 0xe0;
    pub const QUERY_ENDS: usize = 0xe8;
    pub const QUERIES_RESOLVED: usize = 0xf0;
    pub const OPERATION_IN_PLACE: usize = 0x2b0;

    /// State the layer reads from the context when it records a draw or a dispatch: what the
    /// game's three flushes send (the primitive, viewport, scissor, blend factor, stencil
    /// reference, pipeline, the layouts of both kinds, tables, constants and buffers of both
    /// kinds, index and vertex buffers, targets, depth bounds, the order of the depth test,
    /// the shading rate with its picture and a third call beside them, the mask of a quad),
    /// and the heaps.
    pub const STATE: [usize; 26] = [
        0xa0, 0xa8, 0xb0, 0xb8, 0xc0, 0xc8, 0x100, 0x108, 0x110, 0x118, 0x120, 0x138, 0x140, 0x158, 0x160, 0x168, 0x170, 0x178, 0x180,
        0x190, 0x230, 0x258, 0x3f0, 0x3f8, 0x400, 0x470,
    ];
    /// Order: barriers of both forms and a flush at the top of the pipe with its twin
    /// (+0x420, which start-up calls on each list it makes).
    pub const ORDER: [usize; 4] = [0xd0, 0x418, 0x420, 0x490];
    /// The clears of depth and of colour, and the hint the game's clear function gives
    /// around three or more of them: the layer makes the clear where that function returns
    /// (`crate::live::making_clears`).
    pub const CLEARS: [usize; 3] = [0x198, 0x1a0, 0x328];
}

/// What stands behind the game's lists.
pub trait ListCalls: Sync {
    fn begun_anew(&self, list: ListObject);
    /// The game records nothing more into the list until it begins it anew.
    fn closed(&self, list: ListObject);
    /// Work recorded from here on waits for the work before it: a barrier or a flush, of
    /// whatever resources and stages.
    fn order_is_asked(&self, list: ListObject);
    fn wait(&self, list: ListObject, wait: ValueWait);
    /// The value is due once everything recorded so far has run.
    fn write(&self, list: ListObject, write: ValueWrite);
    /// `byte_count` bytes of the game's memory from `source` to `target`, at this point of
    /// the list.
    fn copy_bytes(&self, list: ListObject, target: u64, source: u64, byte_count: u64);
    /// A query begins or ends, or queries are resolved, at this point of the list.
    fn queries(&self, list: ListObject, asked: AskedOfQueries);
}

/// It lives as long as the process: the game keeps its lists in pools and uses them again.
#[repr(C)]
pub struct GameList {
    methods: &'static [*const c_void; SLOT_COUNT],
    fields: [u8; FIELDS_BYTE_COUNT - size_of::<usize>()],
    calls: &'static dyn ListCalls,
}

struct Methods([*const c_void; SLOT_COUNT]);
unsafe impl Sync for Methods {}

static METHODS: Methods = Methods(method_table());

impl GameList {
    pub fn standing(calls: &'static dyn ListCalls) -> ListObject {
        let list = Box::new(Self {
            methods: &METHODS.0,
            fields: [0; _],
            calls,
        });
        ListObject(Box::into_raw(list) as usize)
    }
}

type This = *const GameList;

/// The calls alone are borrowed: the game writes the fields.
///
/// # Safety
/// `this` is a list of ours: the game calls only what it was given.
unsafe fn calls(this: This) -> &'static dyn ListCalls {
    unsafe { (*this).calls }
}

fn list(this: This) -> ListObject {
    ListObject(this as usize)
}

unsafe extern "system" fn reference(_: This) -> u32 {
    1
}

unsafe extern "system" fn close(this: This) -> i32 {
    unsafe { calls(this) }.closed(list(this));
    SUCCESS
}

unsafe extern "system" fn nothing_to_do_at_all(_: This) {}

unsafe extern "system" fn order_is_asked(this: This) {
    unsafe { calls(this) }.order_is_asked(list(this));
}

unsafe extern "system" fn begin_anew(this: This, _memory: usize, _pipeline: usize, _flags: u32) -> i32 {
    unsafe { calls(this) }.begun_anew(list(this));
    SUCCESS
}

/// The flags of a write ask for a time in place of the value.
fn written(value: u64, flags: u32) -> WrittenValue {
    match flags {
        1 => WrittenValue::TimeOfTheGpu,
        2 => WrittenValue::TimeOfTheProcessor,
        _ => WrittenValue::Known(value),
    }
}

unsafe extern "system" fn write_four_bytes(this: This, address: u64, value: u32, _flush: u32, _flags: u32) {
    let place = ValuePlace {
        address,
        size: ValueSize::FourBytes,
    };
    let value = WrittenValue::Known(value.into());
    unsafe { calls(this) }.write(list(this), ValueWrite { place, value });
}

unsafe extern "system" fn write_eight_bytes(this: This, address: u64, value: u64, _flush: u32, flags: u32) {
    let place = ValuePlace {
        address,
        size: ValueSize::EightBytes,
    };
    unsafe { calls(this) }.write(
        list(this),
        ValueWrite {
            place,
            value: written(value, flags),
        },
    );
}

fn wait(this: This, place: ValuePlace, comparison: u32, reference: u64, mask: u64) {
    let Some(comparison) = Comparison::of_number(comparison) else {
        system::unknown_argument("list", "comparison", comparison.into())
    };
    unsafe { calls(this) }.wait(
        list(this),
        ValueWait {
            place,
            comparison,
            mask,
            reference,
        },
    );
}

unsafe extern "system" fn wait_for_four_bytes(this: This, address: u64, comparison: u32, reference: u32, mask: u32, _flags: u32) {
    let place = ValuePlace {
        address,
        size: ValueSize::FourBytes,
    };
    wait(this, place, comparison, reference.into(), mask.into());
}

unsafe extern "system" fn wait_for_eight_bytes(this: This, address: u64, comparison: u32, reference: u64, _flags: u32) {
    let place = ValuePlace {
        address,
        size: ValueSize::EightBytes,
    };
    wait(this, place, comparison, reference, u64::MAX);
}

unsafe extern "system" fn query_begins(this: This, heap: usize, kind: u32, slot: u32) {
    let query = QueryOfAHeap { heap, slot };
    unsafe { calls(this) }.queries(list(this), AskedOfQueries::Begins { query, kind });
}

unsafe extern "system" fn query_ends(this: This, heap: usize, kind: u32, slot: u32) {
    let query = QueryOfAHeap { heap, slot };
    unsafe { calls(this) }.queries(list(this), AskedOfQueries::Ends { query, kind });
}

unsafe extern "system" fn queries_resolved(this: This, heap: usize, kind: u32, first: u32, count: u32, target: usize, byte_offset: u64) {
    let target = ResourceObject(target);
    let resolve = Resolve {
        heap,
        kind,
        first,
        count,
        target,
        byte_offset,
    };
    unsafe { calls(this) }.queries(list(this), AskedOfQueries::Resolved(resolve));
}

/// The bytes `byte_offset..byte_offset + byte_count` of a buffer the device made, if they
/// lie in it.
///
/// # Safety
/// As `resource_object::said_of`.
unsafe fn bytes_of_a_buffer(buffer: usize, byte_offset: u64, byte_count: u64) -> Option<u64> {
    // SAFETY: the caller's.
    let said = unsafe { resource_object::said_of(ResourceObject(buffer)) };
    let end = byte_offset.checked_add(byte_count)?;
    (said.address != 0 && end <= said.description.width()).then(|| said.address + byte_offset)
}

/// A copy that leaves one of its buffers is work nobody can answer: the run ends there.
unsafe extern "system" fn copy_between_buffers(
    this: This,
    target: usize,
    target_offset: u64,
    source: usize,
    source_offset: u64,
    byte_count: u64,
) {
    // SAFETY: the game names resources the device made, which it holds during the call.
    let bytes = unsafe {
        (
            bytes_of_a_buffer(target, target_offset, byte_count),
            bytes_of_a_buffer(source, source_offset, byte_count),
        )
    };
    match bytes {
        (Some(target), Some(source)) => unsafe { calls(this) }.copy_bytes(list(this), target, source, byte_count),
        _ => system::unknown_method("command list", place::COPY_BETWEEN_BUFFERS),
    }
}

unsafe extern "system" fn copy_bytes(this: This, target: u64, source: u64, byte_count: u64, _flags: u32) {
    unsafe { calls(this) }.copy_bytes(list(this), target, source, byte_count);
}

/// The console's copy of a whole resource, with flags. The game's own copies between two
/// resources are answered at its copy function and never arrive here. What arrives is one
/// call with one texture as target and source and the flags `EXPANDS_IN_PLACE`: something
/// the console does to a texture where it lies.
///
/// Read in the one build that exists, not watched in the running game: the one caller
/// outside the copy function names a depth and stencil target it has just drawn with and
/// bound for its shaders to read. The object, its format and what a shader reads from it
/// stay as they were: the console only brings a target's memory into the form its samplers
/// read. Metal keeps no second form of a texture, so there is nothing to do. What the
/// console's driver does is not in the game's image; that the content stays is concluded
/// from target and source being one, and the name of the flag is not known.
///
/// Anything else here (two resources, other flags) is work nobody answered.
unsafe extern "system" fn operation_in_place(_: This, target: usize, source: usize, flags: u32) {
    /// The flags of the one call the game makes. Of the console's interface, like the places.
    const EXPANDS_IN_PLACE: u32 = 0x10;
    if target != source || flags != EXPANDS_IN_PLACE {
        system::unknown_method("command list", place::OPERATION_IN_PLACE)
    }
}

unsafe extern "system" fn unknown<const TENS: usize, const ONES: usize>(_: This) {
    system::unknown_method("command list", (TENS * 10 + ONES) * size_of::<*const c_void>())
}

const fn method_table() -> [*const c_void; SLOT_COUNT] {
    let mut table = [std::ptr::null(); SLOT_COUNT];
    macro_rules! unknown_methods {
        ($($tens:literal)*) => { $(unknown_methods!(@ones $tens: 0 1 2 3 4 5 6 7 8 9);)* };
        (@ones $tens:literal: $($ones:literal)*) => { $(table[$tens * 10 + $ones] = unknown::<$tens, $ones> as *const c_void;)* };
    }
    unknown_methods!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
    table[place::ADD_REFERENCE / 8] = reference as *const c_void;
    table[place::RELEASE / 8] = reference as *const c_void;
    table[place::CLOSE / 8] = close as *const c_void;
    table[place::BEGIN_ANEW / 8] = begin_anew as *const c_void;
    table[place::WRITE_FOUR_BYTES / 8] = write_four_bytes as *const c_void;
    table[place::WRITE_EIGHT_BYTES / 8] = write_eight_bytes as *const c_void;
    table[place::WAIT_FOR_FOUR_BYTES / 8] = wait_for_four_bytes as *const c_void;
    table[place::WAIT_FOR_EIGHT_BYTES / 8] = wait_for_eight_bytes as *const c_void;
    table[place::COPY_BYTES / 8] = copy_bytes as *const c_void;
    table[place::COPY_BETWEEN_BUFFERS / 8] = copy_between_buffers as *const c_void;
    table[place::QUERY_BEGINS / 8] = query_begins as *const c_void;
    table[place::QUERY_ENDS / 8] = query_ends as *const c_void;
    table[place::QUERIES_RESOLVED / 8] = queries_resolved as *const c_void;
    table[place::OPERATION_IN_PLACE / 8] = operation_in_place as *const c_void;
    let mut index = 0;
    while index < place::ORDER.len() {
        table[place::ORDER[index] / 8] = order_is_asked as *const c_void;
        index += 1;
    }
    let nothing_to_do: [&[usize]; 2] = [&place::STATE, &place::CLEARS];
    let mut group = 0;
    while group < nothing_to_do.len() {
        let mut index = 0;
        while index < nothing_to_do[group].len() {
            table[nothing_to_do[group][index] / 8] = nothing_to_do_at_all as *const c_void;
            index += 1;
        }
        group += 1;
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::resource_description::{self, ResourceDescription};
    use crate::platform::resource_object::{MemoryOfTheObject, ResourceOfTheDevice};
    use std::sync::Mutex;

    #[derive(Default)]
    struct Heard(Mutex<Vec<String>>);

    impl ListCalls for Heard {
        fn begun_anew(&self, _: ListObject) {
            self.0.lock().expect("not poisoned").push("begun anew".into());
        }
        fn closed(&self, _: ListObject) {
            self.0.lock().expect("not poisoned").push("closed".into());
        }
        fn order_is_asked(&self, _: ListObject) {
            self.0.lock().expect("not poisoned").push("order".into());
        }
        fn wait(&self, _: ListObject, wait: ValueWait) {
            let ValueWait {
                place,
                comparison,
                mask,
                reference,
            } = wait;
            let said = format!("wait {:#x} {:?} {comparison:?} {reference} {mask:#x}", place.address, place.size);
            self.0.lock().expect("not poisoned").push(said);
        }
        fn write(&self, _: ListObject, write: ValueWrite) {
            let said = format!("write {:#x} {:?} {:?}", write.place.address, write.place.size, write.value);
            self.0.lock().expect("not poisoned").push(said);
        }
        fn copy_bytes(&self, _: ListObject, target: u64, source: u64, byte_count: u64) {
            self.0
                .lock()
                .expect("not poisoned")
                .push(format!("copy {byte_count} bytes from {source:#x} to {target:#x}"));
        }
        fn queries(&self, _: ListObject, asked: AskedOfQueries) {
            self.0.lock().expect("not poisoned").push(format!("{asked:?}"));
        }
    }

    /// The method the game would reach: object, table, byte offset.
    unsafe fn method<F: Copy>(list: ListObject, byte_offset: usize) -> F {
        unsafe { (*(list.0 as *const *const u8)).add(byte_offset).cast::<F>().read() }
    }

    #[test]
    fn the_game_reaches_each_method_at_its_place() {
        let heard: &'static Heard = Box::leak(Box::default());
        let list = GameList::standing(heard);
        let this = list.0 as This;
        let buffer = |byte_count: u32| {
            let mut words = [0; resource_description::WORD_COUNT];
            words[4] = byte_count;
            let memory = Box::leak(vec![0u8; byte_count as usize].into_boxed_slice()).as_ptr() as u64;
            (
                ResourceOfTheDevice::made(ResourceDescription { words }, MemoryOfTheObject::OfTheGame(memory)),
                memory,
            )
        };
        let ((target, target_bytes), (source, source_bytes)) = (buffer(64), buffer(32));
        let between_buffers = format!("copy 8 bytes from {:#x} to {:#x}", source_bytes + 24, target_bytes + 16);
        unsafe {
            method::<unsafe extern "system" fn(This, usize, usize, u32) -> i32>(list, 0x458)(this, 1, 0, 0);
            type WaitForEight = unsafe extern "system" fn(This, u64, u32, u64, u32);
            method::<WaitForEight>(list, 0x250)(this, 0x1000, 7, 5, 1);
            type WaitForFour = unsafe extern "system" fn(This, u64, u32, u32, u32, u32);
            method::<WaitForFour>(list, 0x248)(this, 0x1004, 3, 6, 0xff, 0);
            type WriteEight = unsafe extern "system" fn(This, u64, u64, u32, u32);
            method::<WriteEight>(list, 0x240)(this, 0x2000, 9, 0x800, 0);
            method::<WriteEight>(list, 0x240)(this, 0x2008, 0, 0, 1);
            method::<unsafe extern "system" fn(This, u64, u32, u32, u32)>(list, 0x238)(this, 0x2010, 4, 0, 0);
            method::<unsafe extern "system" fn(This, u64, u64, u64, u32)>(list, 0x1f0)(this, 0x3000, 0x4000, 64, 0);
            method::<unsafe extern "system" fn(This, usize, usize, u32)>(list, 0x2b0)(this, 0x5000, 0x5000, 0x10);
            type BetweenBuffers = unsafe extern "system" fn(This, usize, u64, usize, u64, u64);
            method::<BetweenBuffers>(list, 0x78)(this, target.0, 16, source.0, 24, 8);
            type OneQuery = unsafe extern "system" fn(This, usize, u32, u32);
            method::<OneQuery>(list, 0xe0)(this, 0x6000, 0, 4);
            method::<OneQuery>(list, 0xe8)(this, 0x6000, 0, 4);
            type Resolved = unsafe extern "system" fn(This, usize, u32, u32, u32, usize, u64);
            method::<Resolved>(list, 0xf0)(this, 0x6000, 0, 4, 2, 0x7000, 32);
            for order in place::ORDER {
                method::<unsafe extern "system" fn(This, u32, usize)>(list, order)(this, 1, 0x8000);
            }
            assert_eq!(method::<unsafe extern "system" fn(This) -> i32>(list, 0x48)(this), SUCCESS);
        }
        let heard = heard.0.lock().expect("not poisoned");
        let expected = [
            "begun anew",
            "wait 0x1000 EightBytes GreaterOrEqual 5 0xffffffffffffffff",
            "wait 0x1004 FourBytes Equal 6 0xff",
            "write 0x2000 EightBytes Known(9)",
            "write 0x2008 EightBytes TimeOfTheGpu",
            "write 0x2010 FourBytes Known(4)",
            "copy 64 bytes from 0x4000 to 0x3000",
            between_buffers.as_str(),
            "Begins { query: QueryOfAHeap { heap: 24576, slot: 4 }, kind: 0 }",
            "Ends { query: QueryOfAHeap { heap: 24576, slot: 4 }, kind: 0 }",
            "Resolved(Resolve { heap: 24576, kind: 0, first: 4, count: 2, target: ResourceObject(28672), byte_offset: 32 })",
            "order",
            "order",
            "order",
            "order",
            "closed",
        ];
        assert_eq!(*heard, expected);
    }

    #[test]
    fn the_game_finds_no_room_to_write_commands_itself_and_the_calls_stand_behind_its_fields() {
        let list = GameList::standing(Box::leak(Box::<Heard>::default()));
        for field in [0x18, 0x28, 0x30] {
            assert_eq!(unsafe { ((list.0 + field) as *const u64).read() }, 0);
        }
        assert_eq!(std::mem::offset_of!(GameList, calls), FIELDS_BYTE_COUNT);
        assert!(METHODS.0.iter().all(|method| !method.is_null()));
    }

    /// Every method the census of the game's code found called on a list (`BASE.md`), by the
    /// places the table is built from: no place stands in two groups, and the work nobody
    /// answers stands in none, so it keeps the method that ends the run.
    #[test]
    fn work_nobody_answered_ends_the_run_and_state_and_clears_ask_nothing() {
        let asks_nothing: Vec<usize> = place::STATE.iter().chain(&place::CLEARS).copied().collect();
        let answered = [
            0x08, 0x10, 0x48, 0x78, 0xd0, 0xe0, 0xe8, 0xf0, 0x1f0, 0x238, 0x240, 0x248, 0x250, 0x2b0, 0x418, 0x420, 0x458, 0x490,
        ];
        let distinct: std::collections::BTreeSet<usize> = asks_nothing.iter().chain(&answered).copied().collect();
        assert_eq!(distinct.len(), asks_nothing.len() + answered.len());
        assert_eq!(asks_nothing.len(), 29);
        assert!(distinct.iter().all(|place| place % 8 == 0 && place / 8 < SLOT_COUNT));
        // Draws, dispatches, their forms from a record and of mesh threadgroups, and copies
        // of texture regions.
        for work in [0x60, 0x68, 0x70, 0x1e8, 0x408, 0x2a8] {
            assert!(!distinct.contains(&work), "{work:#x}");
        }
    }
}
