//! A method table whose every slot ends the run by the object's name and the slot's place:
//! what an object of the platform starts from before it puts in the methods the game calls.
use std::ffi::c_void;

use super::system;

/// An object of the platform, by the name a line of the run calls it.
pub trait NamedObject {
    const NAME: &'static str;
}

pub unsafe extern "system" fn unknown<Object: NamedObject, const SLOT: usize>(_: *const c_void) {
    system::unknown_method(Object::NAME, SLOT * size_of::<*const c_void>())
}

/// The table of `$object` with a slot for each number given, all ending the run.
macro_rules! methods_that_end_the_run {
    ($object:ty; $($slot:literal)*) => {
        [$($crate::platform::unknown_methods::unknown::<$object, $slot> as *const ::std::ffi::c_void),*]
    };
}
pub(crate) use methods_that_end_the_run;
