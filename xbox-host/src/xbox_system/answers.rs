//! What every interface of the runtime is made of: a table of methods, and the ways to hand
//! back an answer.
use super::codes::{BUFFER_TOO_SMALL, Code, DONE, NO_SUCH_INTERFACE, WRONG_ARGUMENT};
use super::tasks::calls::{self, Block, Provider};
use super::tasks::edge::queue_of_a_call;
use crate::refusals::give_up;
use bytemuck::NoUninit;
use std::ffi::{c_char, c_void};
use std::sync::Mutex;

/// Any method; what it takes is between the game and the method.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Method(pub *const c_void);

// SAFETY: the address of code.
unsafe impl Sync for Method {}

/// The largest table the game was seen to use.
pub const METHOD_COUNT: usize = 0x280 / 8;

/// An object of the runtime: it has no state of its own and is never freed.
#[repr(C)]
pub struct Object(&'static Method);

impl Object {
    pub const fn of<const COUNT: usize>(methods: &'static [Method; COUNT]) -> Self {
        Self(&methods[0])
    }

    /// The same with each method written down when it is called.
    #[cfg(windows)]
    pub fn watched(&self, name: &str) -> Self {
        // SAFETY: every interface has a table of this size (`interface`).
        let methods = unsafe { crate::calls::edge::watched_table::<METHOD_COUNT>(name, (&raw const *self.0).cast(), 0) };
        // SAFETY: a method is the address of its code.
        Self(unsafe { &*methods.as_ptr().cast() })
    }
}

extern "system" fn no_other_interface(_: *const Object, _: *const c_void, _: *mut c_void) -> Code {
    NO_SUCH_INTERFACE
}

extern "system" fn count_of_references(_: *const Object) -> u32 {
    1
}

/// In the place of a method the game was not seen to call. What the game takes from one is not
/// known, so no answer is safe: it may add it to an address.
extern "system" fn not_known<const OFFSET: usize>() -> Code {
    give_up("a method of an object of the host", format_args!("+{OFFSET:#x}: the game was not seen to call it"))
}

macro_rules! not_known_from {
    ($($row:literal)*) => {
        [$(
            Method(not_known::<{ $row * 0x40 }> as *const c_void),
            Method(not_known::<{ $row * 0x40 + 0x8 }> as *const c_void),
            Method(not_known::<{ $row * 0x40 + 0x10 }> as *const c_void),
            Method(not_known::<{ $row * 0x40 + 0x18 }> as *const c_void),
            Method(not_known::<{ $row * 0x40 + 0x20 }> as *const c_void),
            Method(not_known::<{ $row * 0x40 + 0x28 }> as *const c_void),
            Method(not_known::<{ $row * 0x40 + 0x30 }> as *const c_void),
            Method(not_known::<{ $row * 0x40 + 0x38 }> as *const c_void),
        )*]
    };
}

const NOT_KNOWN: [Method; METHOD_COUNT] = not_known_from!(0 1 2 3 4 5 6 7 8 9);

/// A table with these methods at their byte offsets. The first three are those of an object
/// that lives for ever, unless others are given.
pub const fn table<const COUNT: usize>(known: &[(usize, Method)]) -> [Method; COUNT] {
    let mut methods = [NOT_KNOWN[0]; COUNT];
    let mut place = 0;
    while place < COUNT {
        methods[place] = NOT_KNOWN[place];
        place += 1;
    }
    methods[0] = Method(no_other_interface as *const c_void);
    methods[1] = Method(count_of_references as *const c_void);
    methods[2] = Method(count_of_references as *const c_void);
    let mut next = 0;
    while next < known.len() {
        methods[known[next].0 / size_of::<Method>()] = known[next].1;
        next += 1;
    }
    methods
}

/// The object of an interface: `offset => function`, or `offset => "name of the function"` for
/// one that is refused with `why` and the code `with`.
macro_rules! interface {
    ($object:ident, { $($offset:literal => $function:ident),* $(,)? }) => {
        $crate::xbox_system::answers::interface!($object, refuses with 0, "", { $($offset => $function),* });
    };
    ($object:ident, refuses with $code:expr, $why:expr, { $($offset:literal => $answer:tt),* $(,)? }) => {
        pub static $object: $crate::xbox_system::answers::Object = {
            static METHODS: [$crate::xbox_system::answers::Method; $crate::xbox_system::answers::METHOD_COUNT] =
                $crate::xbox_system::answers::table(&[$(($offset, $crate::xbox_system::answers::method!($code, $why, $answer))),*]);
            $crate::xbox_system::answers::Object::of(&METHODS)
        };
    };
}
macro_rules! method {
    ($code:expr, $why:expr, $name:literal) => {{
        extern "system" fn refused() -> $crate::xbox_system::codes::Code {
            $crate::refusals::refuse($name, $why);
            $code
        }
        $crate::xbox_system::answers::Method(refused as *const std::ffi::c_void)
    }};
    ($code:expr, $why:expr, $function:ident) => {
        $crate::xbox_system::answers::Method($function as *const std::ffi::c_void)
    };
}
pub(crate) use {interface, method};

/// # Safety
/// `out` is writable or null.
pub unsafe fn give<T>(out: *mut T, value: T) -> Code {
    if out.is_null() {
        return WRONG_ARGUMENT;
    }
    // SAFETY: as the caller says.
    unsafe { out.write(value) };
    DONE
}

/// Text with its closing zero, and how many bytes that is.
///
/// # Safety
/// `buffer` has room for `room` bytes; `used` is writable or null.
pub unsafe fn give_text(text: &str, room: usize, buffer: *mut c_char, used: *mut usize) -> Code {
    let byte_count = text.len() + 1;
    if buffer.is_null() {
        return WRONG_ARGUMENT;
    }
    if room < byte_count {
        return BUFFER_TOO_SMALL;
    }
    // SAFETY: as the caller says, and there is room.
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), buffer.cast(), text.len());
        buffer.add(text.len()).write(0);
        if !used.is_null() {
            used.write(byte_count);
        }
    }
    DONE
}

/// Answers an asynchronous call whose end is known already. `identity` is the function that
/// was called; `result_of` takes the same.
///
/// # Safety
/// As `calls::begin`.
pub unsafe fn answer_later<T: NoUninit>(block: *mut Block, identity: *const c_void, end: Result<T, Code>) -> Code {
    // SAFETY: as the caller says.
    unsafe { begin(block, identity, Provider::Known(end.map(|result| bytemuck::bytes_of(&result).to_vec()))) }
}

/// Answers an asynchronous call by `work`, which takes a while and runs on the call's queue.
///
/// # Safety
/// As `calls::begin`.
pub unsafe fn later(block: *mut Block, identity: *const c_void, work: impl Fn() -> Result<Vec<u8>, Code> + Send + Sync + 'static) -> Code {
    // SAFETY: as the caller says.
    unsafe { begin(block, identity, Provider::OfTheHost { work: Box::new(work), result: Mutex::default() }) }
}

/// # Safety
/// As `calls::begin`.
unsafe fn begin(block: *mut Block, identity: *const c_void, provider: Provider) -> Code {
    // SAFETY: as the caller says.
    unsafe {
        match queue_of_a_call(block) {
            Some(queue) => calls::begin(block, queue, identity.addr(), provider),
            None => WRONG_ARGUMENT,
        }
    }
}

/// # Safety
/// `block` began with `answer_later::<T>`; `out` is writable or null.
pub unsafe fn result_of<T: NoUninit>(block: *mut Block, identity: *const c_void, out: *mut T) -> Code {
    // SAFETY: as the caller says.
    unsafe { calls::result(block, identity.addr(), out.cast(), size_of::<T>()) }.err().unwrap_or(DONE)
}

/// A registration for changes that never come: the host's answers stand for the whole run.
pub const REGISTRATION: u64 = 1;

/// Every function that ends such a registration: there is nothing to wait for.
pub extern "system" fn registration_is_ended() -> bool {
    true
}
