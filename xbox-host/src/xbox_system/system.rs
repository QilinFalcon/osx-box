//! What the runtime says of the console, of the game's own identity, and of its local folder.
use super::answers::{Object, give, give_text, interface};
use super::codes::{Code, NOT_SUPPORTED};
use super::identity;
use std::ffi::c_char;

const NOT_HERE: &str = "a Mac has no such part of the console";

interface!(FEATURES, { 0x18 => is_there });
interface!(GAME, refuses with NOT_SUPPORTED, NOT_HERE, { 0x18 => title, 0x20 => "XLaunchNewGame" });
interface!(CONSOLE, { 0x18 => console, 0x20 => sandbox, 0x28 => device });
interface!(KIND_OF_CONSOLE, { 0x18 => kind_of_console });
interface!(LOCAL_FOLDER, { 0x20 => folder, 0x28 => space });
interface!(EVENTS, refuses with NOT_SUPPORTED, "events go to nobody", { 0x18 => "XGameEventWrite" });
interface!(PANELS, refuses with NOT_SUPPORTED, NOT_HERE, {
    0x38 => "XGameUiShowPlayerProfileCardAsync", 0x40 => "XGameUiShowPlayerProfileCardResult",
    0x88 => "XGameUiShowTextEntryAsync", 0x90 => "XGameUiShowTextEntryResultSize",
    0x98 => "XGameUiShowTextEntryResult",
});
interface!(SPEECH, refuses with NOT_SUPPORTED, NOT_HERE, {
    0x40 => "XSpeechSynthesizerEnumerateInstalledVoices", 0x48 => "XSpeechSynthesizerCreate",
    0x50 => "XSpeechSynthesizerCloseHandle", 0x58 => "XSpeechSynthesizerSetDefaultVoice",
    0x60 => "XSpeechSynthesizerSetCustomVoice", 0x68 => "XSpeechSynthesizerCreateStreamFromText",
    0x70 => "XSpeechSynthesizerCloseStreamHandle", 0x78 => "XSpeechSynthesizerGetStreamDataSize",
    0x80 => "XSpeechSynthesizerGetStreamData", 0xA8 => "XSpeechSynthesizerCreateStreamFromSsml",
});

/// `XGameRuntimeIsFeatureAvailable`. The game asks for the network and for events.
extern "system" fn is_there(_: *const Object, feature: u32) -> bool {
    const NETWORK: u32 = 10;
    feature == NETWORK
}

/// `XGameGetXboxTitleId`.
unsafe extern "system" fn title(_: *const Object, out: *mut u32) -> Code {
    // SAFETY: the game's variable.
    unsafe { give(out, identity::of_the_game().title) }
}

/// `XSystemGetConsoleId`.
unsafe extern "system" fn console(_: *const Object, room: usize, buffer: *mut c_char, used: *mut usize) -> Code {
    // SAFETY: the game's buffer and variable; so in the two below.
    unsafe { give_text("00000000.00000000.00000000.00000000.00", room, buffer, used) }
}

/// `XSystemGetXboxLiveSandboxId`.
unsafe extern "system" fn sandbox(_: *const Object, room: usize, buffer: *mut c_char, used: *mut usize) -> Code {
    // SAFETY: as above.
    unsafe { give_text("RETAIL", room, buffer, used) }
}

/// `XSystemGetAppSpecificDeviceId`.
unsafe extern "system" fn device(_: *const Object, room: usize, buffer: *mut c_char, used: *mut usize) -> Code {
    // SAFETY: as above.
    unsafe { give_text("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=", room, buffer, used) }
}

/// `XSystemAnalyticsInfo`; a version is revision, build, minor and major.
#[repr(C)]
struct KindOfConsole {
    system: [u16; 4],
    system_below: [u16; 4],
    family: [u8; 64],
    form: [u8; 64],
}

fn text_of_64(text: &str) -> [u8; 64] {
    let mut bytes = [0; 64];
    bytes[..text.len()].copy_from_slice(text.as_bytes());
    bytes
}

/// `XSystemGetAnalyticsInfo`. The game asks a system of build 26100.9628 or later for more of
/// its graphics, which the layer has not been asked for yet. This one is older.
unsafe extern "system" fn kind_of_console(_: *const Object, out: *mut KindOfConsole) -> *mut KindOfConsole {
    const VERSION: [u16; 4] = [0, 22000, 0, 10];
    let kind =
        KindOfConsole { system: VERSION, system_below: VERSION, family: text_of_64("Windows.Xbox"), form: text_of_64("Xbox Series X") };
    // SAFETY: the room the game's compiler made for the result.
    unsafe { give(out, kind) };
    out
}

/// `XPersistentLocalStorageGetPath`.
unsafe extern "system" fn folder(_: *const Object, room: usize, buffer: *mut c_char, used: *mut usize) -> Code {
    match crate::settings::local_folder() {
        // SAFETY: the game's buffer and variable.
        Some(folder) => unsafe { give_text(&folder, room, buffer, used) },
        None => {
            crate::refusals::refuse("XPersistentLocalStorageGetPath", "the launcher names no folder");
            NOT_SUPPORTED
        }
    }
}

/// `XPersistentLocalStorageSpaceInfo`.
#[repr(C)]
struct Space {
    free_byte_count: u64,
    byte_count: u64,
}

/// `XPersistentLocalStorageGetSpaceInfo`: what the game's own file asks for.
unsafe extern "system" fn space(_: *const Object, out: *mut Space) -> Code {
    const BYTE_COUNT: u64 = 2 << 30;
    // SAFETY: the game's variable.
    unsafe { give(out, Space { free_byte_count: BYTE_COUNT, byte_count: BYTE_COUNT }) }
}
