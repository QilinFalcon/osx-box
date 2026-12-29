//! The game's name in the Dock and the switcher, where the process would be called "wine". Only
//! a bundle can say its name in public ways; this is the call browsers name their helpers with.
use objc2_foundation::NSString;
use std::ffi::{CStr, c_void};

const NAME: &str = "Grand Theft Auto VI";
/// `kLSDefaultSessionID`.
const THIS_SESSION: i32 = -2;

type OwnNumber = unsafe extern "C" fn() -> *const c_void;
type SetWord = unsafe extern "C" fn(session: i32, app: *const c_void, key: *const c_void, word: *const c_void, all: *mut c_void) -> i32;

fn of_the_system(name: &CStr) -> Option<*mut c_void> {
    // SAFETY: a name that ends, looked for in the libraries the process has loaded.
    let at = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    (!at.is_null()).then_some(at)
}

/// # Safety
/// It reads no words.
pub unsafe extern "C" fn give_name(_: *mut c_void) -> i32 {
    i32::from(!give())
}

/// False where this macOS has no such call: the name stays Wine's. Once the process is an app.
pub fn give() -> bool {
    let calls = [c"_LSGetCurrentApplicationASN", c"_LSSetApplicationInformationItem", c"_kLSDisplayNameKey"].map(of_the_system);
    let [Some(own_number), Some(set_word), Some(key)] = calls else { return false };
    let name = NSString::from_str(NAME);
    // SAFETY: LaunchServices' own functions and constant with their types; an `NSString` is a
    // `CFString`, and it stands during the call.
    unsafe {
        let own_number: OwnNumber = std::mem::transmute(own_number);
        let set_word: SetWord = std::mem::transmute(set_word);
        let app = own_number();
        !app.is_null() && set_word(THIS_SESSION, app, key.cast::<*const c_void>().read(), (&raw const *name).cast(), std::ptr::null_mut()) == 0
    }
}
