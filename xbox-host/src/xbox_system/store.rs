//! The store without a connection: the installed game has its licence, nothing else has one,
//! and nothing can be looked up or bought.
use super::answers::{Object, REGISTRATION, answer_later, give, interface, registration_is_ended, result_of};
use super::codes::{Code, NO_CONNECTION, NO_LICENCE};
use super::identity;
use super::packages::IDENTIFIER;
use super::tasks::calls::{self, Block};
use bytemuck::{NoUninit, Zeroable};
use std::ffi::{CStr, c_char, c_void};

interface!(STORE, refuses with NO_CONNECTION, "the host has no store", {
    0x18 => open, 0x20 => close,
    0x28 => "XStoreQueryAssociatedProductsAsync", 0x30 => "XStoreQueryAssociatedProductsResult",
    0x48 => "XStoreQueryEntitledProductsAsync", 0x50 => "XStoreQueryEntitledProductsResult",
    0x78 => "XStoreEnumerateProductsQuery", 0x80 => query_has_more, 0x88 => "XStoreProductsQueryNextPageAsync",
    0x90 => "XStoreProductsQueryNextPageResult", 0x98 => close,
    0xA0 => ask_licence_of_a_package, 0xA8 => licence_of_a_package, 0xB0 => is_licence_valid, 0xB8 => close,
    0xE0 => ask_licence_of_the_game, 0xE8 => licence_of_the_game,
    0x108 => "XStoreQueryConsumableBalanceRemainingAsync", 0x110 => "XStoreQueryConsumableBalanceRemainingResult",
    0x118 => "XStoreReportConsumableFulfillmentAsync",
    0x128 => "XStoreGetUserCollectionsIdAsync", 0x130 => "XStoreGetUserCollectionsIdResultSize",
    0x138 => "XStoreGetUserCollectionsIdResult", 0x140 => "XStoreGetUserPurchaseIdAsync",
    0x148 => "XStoreGetUserPurchaseIdResultSize", 0x150 => "XStoreGetUserPurchaseIdResult",
    0x188 => "XStoreShowPurchaseUIAsync", 0x1A8 => "XStoreShowRedeemTokenUIAsync",
    0x1B8 => ask_updates, 0x1C0 => update_count, 0x1C8 => "XStoreQueryGameAndDlcPackageUpdatesResult",
    0x1E0 => "XStoreDownloadPackageUpdatesAsync", 0x1E8 => "XStoreDownloadPackageUpdatesResult",
    0x1F0 => "XStoreDownloadAndInstallPackagesAsync", 0x1F8 => "XStoreDownloadAndInstallPackagesResultCount",
    0x200 => "XStoreDownloadAndInstallPackagesResult", 0x208 => "XStoreQueryPackageIdentifier",
    0x210 => register, 0x218 => registration_is_ended, 0x220 => register, 0x228 => registration_is_ended,
    0x258 => "XStoreShowProductPageUIAsync",
});
interface!(LICENCES_OF_ADDITIONS, refuses with NO_LICENCE, "the game has no additions", {
    0x238 => ask_licence_of_an_addition, 0x240 => licence_of_an_addition,
});

/// Handles are never looked into.
const CONTEXT: u64 = 1;
const LICENCE: u64 = 1;

/// `XStoreCreateContext`.
unsafe extern "system" fn open(_: *const Object, _user: u64, out: *mut u64) -> Code {
    // SAFETY: the game's variable; so in every method below.
    unsafe { give(out, CONTEXT) }
}

extern "system" fn close(_: *const Object, _handle: u64) {}

/// `XStoreProductsQueryHasMorePages`.
extern "system" fn query_has_more(_: *const Object, _query: u64) -> bool {
    false
}

/// `XStoreAcquireLicenseForPackageAsync`.
unsafe extern "system" fn ask_licence_of_a_package(_: *const Object, _store: u64, package: *const c_char, block: *mut Block) -> Code {
    // SAFETY: the game gives text that ends with a zero.
    let is_ours = !package.is_null() && unsafe { CStr::from_ptr(package) }.to_bytes() == IDENTIFIER.as_bytes();
    // SAFETY: the game's block.
    unsafe { answer_later(block, ask_licence_of_a_package as *const c_void, if is_ours { Ok(LICENCE) } else { Err(NO_LICENCE) }) }
}

/// `XStoreAcquireLicenseForPackageResult`.
unsafe extern "system" fn licence_of_a_package(_: *const Object, block: *mut Block, out: *mut u64) -> Code {
    // SAFETY: the game's block and variable.
    unsafe { result_of(block, ask_licence_of_a_package as *const c_void, out) }
}

/// `XStoreIsLicenseValid`.
extern "system" fn is_licence_valid(_: *const Object, licence: u64) -> bool {
    licence == LICENCE
}

/// `XStoreAcquireLicenseForDurablesAsync`.
unsafe extern "system" fn ask_licence_of_an_addition(_: *const Object, _store: u64, _product: *const c_char, block: *mut Block) -> Code {
    // SAFETY: the game's block.
    unsafe { answer_later::<u64>(block, ask_licence_of_an_addition as *const c_void, Err(NO_LICENCE)) }
}

/// `XStoreAcquireLicenseForDurablesResult`.
unsafe extern "system" fn licence_of_an_addition(_: *const Object, block: *mut Block, out: *mut u64) -> Code {
    // SAFETY: the game's block and variable.
    unsafe { result_of(block, ask_licence_of_an_addition as *const c_void, out) }
}

/// `XStoreGameLicense`.
#[repr(C)]
#[derive(Clone, Copy, NoUninit, Zeroable)]
struct LicenceOfTheGame {
    product: [u8; 18],
    is_valid: u8,
    is_a_trial_of_this_user: u8,
    is_on_a_disc: u8,
    is_a_trial: u8,
    _gap: [u8; 2],
    trial_seconds_left: u32,
    trial: [u8; 64],
    _second_gap: [u8; 4],
    ends_at: i64,
}

/// The last second of the year 9999, as the store writes "never".
const NEVER: i64 = 253_402_300_799;

fn valid_licence(product: &str) -> LicenceOfTheGame {
    let mut licence = LicenceOfTheGame { is_valid: 1, ends_at: NEVER, ..Zeroable::zeroed() };
    // The last byte stays zero.
    let room = licence.product.len() - 1;
    licence.product[..room].iter_mut().zip(product.bytes()).for_each(|(to, from)| *to = from);
    licence
}

/// `XStoreQueryGameLicenseAsync`.
unsafe extern "system" fn ask_licence_of_the_game(_: *const Object, _store: u64, block: *mut Block) -> Code {
    let licence = valid_licence(&identity::of_the_game().product);
    // SAFETY: the game's block.
    unsafe { answer_later(block, ask_licence_of_the_game as *const c_void, Ok(licence)) }
}

/// `XStoreQueryGameLicenseResult`.
unsafe extern "system" fn licence_of_the_game(_: *const Object, block: *mut Block, out: *mut LicenceOfTheGame) -> Code {
    // SAFETY: the game's block and variable.
    unsafe { result_of(block, ask_licence_of_the_game as *const c_void, out) }
}

/// `XStoreQueryGameAndDlcPackageUpdatesAsync`: none.
unsafe extern "system" fn ask_updates(_: *const Object, _store: u64, block: *mut Block) -> Code {
    // SAFETY: the game's block.
    unsafe { answer_later(block, ask_updates as *const c_void, Ok([0_u8; 0])) }
}

/// `XStoreQueryGameAndDlcPackageUpdatesResultCount`.
unsafe extern "system" fn update_count(_: *const Object, block: *mut Block, out: *mut u32) -> Code {
    // SAFETY: the game's block and variable.
    let (status, _) = unsafe { calls::result_byte_count(block) };
    // SAFETY: as above.
    if status < 0 { status } else { unsafe { give(out, 0) } }
}

/// `XStoreRegisterGameLicenseChanged` and `XStoreRegisterPackageLicenseLost`.
unsafe extern "system" fn register(
    _: *const Object,
    _of: u64,
    _queue: *const c_void,
    _context: *const c_void,
    _callback: *const c_void,
    out: *mut u64,
) -> Code {
    // SAFETY: the game's variable.
    unsafe { give(out, REGISTRATION) }
}

const _: () = assert!(size_of::<LicenceOfTheGame>() == 104);
