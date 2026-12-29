//! The installed game as a package: one, whole, with nothing left to download.
use super::answers::{Object, REGISTRATION, give, give_text, interface, registration_is_ended};
use super::codes::{Code, DONE, NOT_SUPPORTED};
use std::ffi::{c_char, c_void};

/// How the runtime calls the game's package; the game only hands it back.
pub const IDENTIFIER: &str = "installed-game";

interface!(PACKAGES, refuses with NOT_SUPPORTED, "the game is installed whole and has no other package", {
    0x18 => identifier, 0x20 => is_packaged, 0x28 => watch_installation, 0x30 => end_watch,
    0x38 => progress, 0x48 => register, 0x50 => registration_is_ended, 0x60 => availability,
    0x70 => "XPackageChangeChunkInstallOrder", 0x80 => "XPackageInstallChunksAsync",
    0x88 => "XPackageInstallChunksResult", 0x90 => "XPackageEstimateDownloadSize",
    0x98 => "XPackageUninstallChunks", 0xC8 => "XPackageGetMountPath", 0xD0 => close_mount,
    0x110 => uninstall, 0x128 => "XPackageMountWithUiAsync",
    0x130 => "XPackageMountWithUiResult", 0x138 => list_packages,
});

/// `XPackageGetCurrentProcessPackageIdentifier`.
unsafe extern "system" fn identifier(_: *const Object, room: usize, buffer: *mut c_char) -> Code {
    // SAFETY: the game's buffer.
    unsafe { give_text(IDENTIFIER, room, buffer, std::ptr::null_mut()) }
}

/// `XPackageIsPackagedProcess`.
extern "system" fn is_packaged(_: *const Object) -> bool {
    true
}

const WATCH: u64 = 1;

/// `XPackageCreateInstallationMonitor`.
unsafe extern "system" fn watch_installation(
    _: *const Object,
    _package: *const c_char,
    _part_count: u32,
    _parts: *const c_void,
    _interval: u32,
    _queue: *const c_void,
    out: *mut u64,
) -> Code {
    // SAFETY: the game's variable.
    unsafe { give(out, WATCH) }
}

/// `XPackageCloseInstallationMonitorHandle`.
extern "system" fn end_watch(_: *const Object, _watch: u64) {}

/// `XPackageInstallationProgress`.
#[repr(C)]
struct Progress {
    byte_count: u64,
    installed_byte_count: u64,
    byte_count_to_start: u64,
    can_start: bool,
    is_complete: bool,
}

/// `XPackageGetInstallationProgress`. Only the share that is installed matters.
unsafe extern "system" fn progress(_: *const Object, _watch: u64, out: *mut Progress) {
    let whole = Progress { byte_count: 1, installed_byte_count: 1, byte_count_to_start: 1, can_start: true, is_complete: true };
    // SAFETY: the game's variable.
    unsafe { give(out, whole) };
}

/// `XPackageRegisterInstallationProgressChanged`.
unsafe extern "system" fn register(
    _: *const Object,
    _watch: u64,
    _context: *const c_void,
    _callback: *const c_void,
    out: *mut u64,
) -> Code {
    // SAFETY: the game's variable.
    unsafe { give(out, REGISTRATION) }
}

/// `XPackageChunkAvailability::Ready`.
const READY: u32 = 0;

/// `XPackageFindChunkAvailability`.
unsafe extern "system" fn availability(
    _: *const Object,
    _package: *const c_char,
    _part_count: u32,
    _parts: *const c_void,
    out: *mut u32,
) -> Code {
    // SAFETY: the game's variable.
    unsafe { give(out, READY) }
}

/// `XPackageCloseMountHandle`: none was given.
extern "system" fn close_mount(_: *const Object, _mount: u64) {}

/// `XPackageUninstallPackage`, which says whether the package is gone.
extern "system" fn uninstall(_: *const Object, _package: *const c_char) -> bool {
    crate::refusals::refuse("XPackageUninstallPackage", "the host removes nothing");
    false
}

/// `XPackageEnumeratePackages`: the callback is for each other package, and there is none.
extern "system" fn list_packages(_: *const Object, _kind: u32, _scope: u32, _context: *const c_void, _callback: *const c_void) -> Code {
    DONE
}
