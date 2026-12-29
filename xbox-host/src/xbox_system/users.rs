//! Who plays: one local user, signed in from the start and never out. He has no account at
//! Microsoft, so whatever needs one is refused.
use super::answers::{Object, REGISTRATION, answer_later, give, give_text, interface, registration_is_ended, result_of};
use super::codes::{Code, NO_CONNECTION, NO_SUCH_USER, WRONG_ARGUMENT};
use super::tasks::calls::Block;
use std::ffi::{c_char, c_void};

const NAME: &str = "Player";
/// A handle that is never null and never looked into.
const HANDLE: u64 = 1;
const LOCAL_ID: u64 = 1;
/// Who the saves of the host before this one belong to, by the name of their folder; so low a
/// number that it is nobody's at Xbox.
const ID: u64 = 0x0009_0000_0000_0001;

/// `XUserState::SignedIn`, `XUserAgeGroup::Adult`, `XUserPrivilegeDenyReason::Restricted`.
const SIGNED_IN: u32 = 0;
const ADULT: u32 = 3;
const RESTRICTED: u32 = 2;

const WHY: &str = "the user has no account";

interface!(USERS, refuses with NO_CONNECTION, WHY, {
    0x18 => duplicate, 0x20 => close, 0x28 => compare, 0x38 => add, 0x40 => added,
    0x48 => local_id, 0x50 => find_by_local_id, 0x58 => id, 0x60 => find_by_id,
    0x68 => is_guest, 0x70 => state, 0x98 => age_group, 0xA0 => has_privilege,
    0xA8 => "XUserResolvePrivilegeWithUiAsync", 0xB0 => "XUserResolvePrivilegeWithUiResult",
    0xB8 => "XUserGetTokenAndSignatureAsync", 0xC0 => "XUserGetTokenAndSignatureResultSize",
    0xC8 => "XUserGetTokenAndSignatureResult",
    0x108 => register, 0x110 => registration_is_ended,
});
interface!(NAMES_OF_USERS, refuses with NO_CONNECTION, WHY, { 0x18 => name });

/// # Safety
/// `out` is writable or null.
unsafe fn of_the_user<T>(user: u64, out: *mut T, value: T) -> Code {
    // SAFETY: as the caller says.
    if user == HANDLE { unsafe { give(out, value) } } else { WRONG_ARGUMENT }
}

unsafe extern "system" fn duplicate(_: *const Object, user: u64, out: *mut u64) -> Code {
    // SAFETY: the game's variable; so in every method below.
    unsafe { of_the_user(user, out, HANDLE) }
}

extern "system" fn close(_: *const Object, _user: u64) {}

extern "system" fn compare(_: *const Object, one: u64, other: u64) -> i32 {
    one.cmp(&other) as i32
}

unsafe extern "system" fn add(_: *const Object, _options: u32, block: *mut Block) -> Code {
    // SAFETY: the game's block.
    unsafe { answer_later(block, add as *const c_void, Ok(HANDLE)) }
}

unsafe extern "system" fn added(_: *const Object, block: *mut Block, out: *mut u64) -> Code {
    // SAFETY: the game's block and variable.
    unsafe { result_of(block, add as *const c_void, out) }
}

unsafe extern "system" fn local_id(_: *const Object, user: u64, out: *mut u64) -> Code {
    // SAFETY: the game's variable.
    unsafe { of_the_user(user, out, LOCAL_ID) }
}

unsafe extern "system" fn find_by_local_id(_: *const Object, id: u64, out: *mut u64) -> Code {
    // SAFETY: the game's variable.
    if id == LOCAL_ID { unsafe { give(out, HANDLE) } } else { NO_SUCH_USER }
}

unsafe extern "system" fn id(_: *const Object, user: u64, out: *mut u64) -> Code {
    // SAFETY: the game's variable.
    unsafe { of_the_user(user, out, ID) }
}

unsafe extern "system" fn find_by_id(_: *const Object, id: u64, out: *mut u64) -> Code {
    // SAFETY: the game's variable.
    if id == ID { unsafe { give(out, HANDLE) } } else { NO_SUCH_USER }
}

unsafe extern "system" fn is_guest(_: *const Object, user: u64, out: *mut bool) -> Code {
    // SAFETY: the game's variable.
    unsafe { of_the_user(user, out, false) }
}

unsafe extern "system" fn state(_: *const Object, user: u64, out: *mut u32) -> Code {
    // SAFETY: the game's variable.
    unsafe { of_the_user(user, out, SIGNED_IN) }
}

unsafe extern "system" fn age_group(_: *const Object, user: u64, out: *mut u32) -> Code {
    // SAFETY: the game's variable.
    unsafe { of_the_user(user, out, ADULT) }
}

/// Every privilege is one of Xbox's network.
unsafe extern "system" fn has_privilege(
    _: *const Object,
    user: u64,
    _options: u32,
    _privilege: u32,
    has: *mut bool,
    why_not: *mut u32,
) -> Code {
    // SAFETY: the game's variables; the second may be null.
    unsafe {
        if !why_not.is_null() {
            why_not.write(RESTRICTED);
        }
        of_the_user(user, has, false)
    }
}

unsafe extern "system" fn register(
    _: *const Object,
    _queue: *const c_void,
    _context: *const c_void,
    _callback: *const c_void,
    out: *mut u64,
) -> Code {
    // SAFETY: the game's variable.
    unsafe { give(out, REGISTRATION) }
}

unsafe extern "system" fn name(_: *const Object, user: u64, _component: u32, room: usize, buffer: *mut c_char, used: *mut usize) -> Code {
    if user != HANDLE {
        return WRONG_ARGUMENT;
    }
    // SAFETY: the game's buffer and variable.
    unsafe { give_text(NAME, room, buffer, used) }
}
