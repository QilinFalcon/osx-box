//! The functions the game looks up in `xgameruntime`.
use super::answers::Object;
use super::codes::{Code, DONE, NO_SUCH_INTERFACE};
use super::{network, packages, saves, screen, store, system, tasks, users};
#[cfg(windows)]
use std::collections::BTreeMap;
use std::ffi::{CStr, c_char};
#[cfg(windows)]
use std::sync::{Mutex, PoisonError};

/// An interface's name as the game's memory holds it.
type Name = u128;

const INTERFACES: [(Name, &Object); 17] = [
    (0x283462EBC9E3BE9440301FCF073B7DCB, &tasks::edge::TASKS),
    (0xF3EBC598070976944BFB706E35F07670, &screen::SCREEN),
    (0x405BCDD2F005AD8D4FE3EDB98836FE87, &system::FEATURES),
    (0x4D0B9654F0EDCAA5409BBFE7BBFBDCC7, &system::EVENTS),
    (0x342F7CAB1A93B5974A0664192549F142, &system::GAME),
    (0xCC37F861C08DA39945905542EAF669DF, &system::PANELS),
    (0x9B6C0C1E9A9A5D814A9CB738B884675D, &system::KIND_OF_CONSOLE),
    (0xCFB4EFE6A4B4F5A94834E18B1861CF2E, &system::CONSOLE),
    (0xD6072AE6BD37378C41D95A7E41A4E10C, &system::LOCAL_FOLDER),
    (0x7DAA379BADD6519E46928C4DD722B373, &system::SPEECH),
    (0xE032CE55BBCC8EA3476391F901ACD177, &users::USERS),
    (0x745BEBF9434C19A14A947676CEF4FAC0, &users::NAMES_OF_USERS),
    (0x40B04CAC9999A0BA43F4AB700B9D556E, &packages::PACKAGES),
    (0xB3837E3C7144EAB5465839AFBF2346B2, &network::NETWORK),
    (0x449A9EDCDF66C6824A052414B09D803C, &store::STORE),
    (0x5DAEB3FB0AC5CD974B76E71D2D42FEA5, &store::LICENCES_OF_ADDITIONS),
    (0xF9936590DA9A358E40A3F14A1BFFF3AF, &saves::SAVES),
];

/// What the game calls goes through the host's record of its calls.
#[cfg(windows)]
fn handed_out(name: Name, object: &'static Object) -> *const Object {
    static WATCHED: Mutex<BTreeMap<Name, &'static Object>> = Mutex::new(BTreeMap::new());
    let mut watched = WATCHED.lock().unwrap_or_else(PoisonError::into_inner);
    *watched.entry(name).or_insert_with(|| Box::leak(Box::new(object.watched(&format!("runtime {:08x}", name as u32)))))
}

#[cfg(not(windows))]
fn handed_out(_: Name, object: &'static Object) -> *const Object {
    object
}

/// # Safety
/// `interface` points to an interface's name, `out` to room for its object.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn QueryApiImpl(_class: *const Name, interface: *const Name, out: *mut *const Object) -> Code {
    // SAFETY: as the caller says; the name is aligned only as its parts are.
    let name = unsafe { interface.read_unaligned() };
    let found = INTERFACES.iter().find(|(known, _)| *known == name);
    // SAFETY: as the caller says.
    unsafe { out.write(found.map_or(std::ptr::null(), |(name, object)| handed_out(*name, object))) };
    if found.is_none() {
        crate::refusals::refuse("an interface of the runtime", format_args!("the host has none named {name:032x}"));
        return NO_SUCH_INTERFACE;
    }
    DONE
}

/// The runtime needs nothing before its first use. The game looks for four functions that begin
/// it and calls the newest there is; without `InitializeApiImplEx`, here the same function, it
/// refuses itself every call that comes before its own beginning.
#[unsafe(no_mangle)]
pub extern "system" fn InitializeApiImplEx2(_: u64, _: u64, _options: u64, _: u64) -> Code {
    DONE
}

#[unsafe(no_mangle)]
pub extern "system" fn UninitializeApiImpl() -> Code {
    DONE
}

/// # Safety
/// `text` is null or ends with a zero.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XErrorReport(code: Code, text: *const c_char) {
    // SAFETY: as the caller says.
    let text = if text.is_null() { "".into() } else { unsafe { CStr::from_ptr(text) }.to_string_lossy() };
    crate::refusals::refuse("the game's call of the runtime", format_args!("{code:#010x} {text}"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_void;

    #[test]
    fn a_method_is_found_at_its_place_and_a_known_refusal_has_its_name() {
        let mut object = std::ptr::null();
        // SAFETY: names and variables of the test; a table's fourth entry is `XStoreCreateContext`.
        unsafe {
            let mut find = |name: Name| QueryApiImpl(&name, &name, &mut object);
            assert_eq!(find(1), NO_SUCH_INTERFACE);
            assert_eq!(find(INTERFACES[14].0), DONE);
            let methods = *object.cast::<*const *const c_void>();
            let open: extern "system" fn(*const Object, u64, *mut u64) -> Code = std::mem::transmute(*methods.add(0x18 / 8));
            let mut store = 0;
            assert_eq!((open(object, 0, &mut store), store), (DONE, 1));
            let purchase: extern "system" fn(*const Object) -> Code = std::mem::transmute(*methods.add(0x188 / 8));
            assert!(purchase(object) < 0);
        }
        assert!(crate::refusals::report().contains("XStoreShowPurchaseUIAsync"));
    }
}
