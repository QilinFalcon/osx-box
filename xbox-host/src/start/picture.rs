//! The size of the picture, and who enlarges it: the one place where the host changes what the
//! game's own code decides.
//!
//! The game has no setting for either. Its modes and its rules are fixed in its code: on this
//! console it shows 3840 x 2160 and draws two thirds of that a side for an upscaler of its own;
//! FidelityFX, in whose place the layer stands with Apple's, it takes on the smaller console
//! only. So
//! - the call that puts the video settings into force goes through the host, which writes the
//!   size to show into them first;
//! - the smaller console's choice of the upscaler holds here too, or, without a size to draw,
//!   on no console. The game goes on asking whether FidelityFX is there;
//! - FidelityFX's own method says the size to draw, in the game's table of its methods;
//! - the game stops where a room made for the targets of 3840 x 2160 is left with more than
//!   2 MB. Smaller targets leave more, and that stop is passed over.
use super::detours::{distance, way_to};
use super::{code_of_the_game, sections_of_the_game, write};
use crate::patterns::{Pattern, target};
use crate::settings::{self, Size};
use std::ffi::c_void;
use std::sync::OnceLock;

/// `add rsi, its place in all settings ; mov edx, ebx ; mov rcx, rsi ; call`.
const THE_CALL: &str = "48 81 C6 98 0C 00 00 89 DA 48 89 F1 E8";
/// In the function called: the shown width is compared with `[rsi+204h]`, and both are set.
const THE_SETTINGS: &str = "8B 0D ? ? ? ? 8B 86 04 02 00 00 39 C1 75 0D 8B 96 08 02 00 00 E8";
const WIDTH_IN_THE_SETTINGS: usize = 0x204;
/// How far into the function that may be.
const NEAR_ITS_BEGINNING: usize = 0x100;

/// `and cl, 40h ; cmp cl, 1 ; mov ecx, 7 ; sbb ecx, 0 ; test al, al ; mov eax, 6 ; cmovne eax,
/// ecx`: FidelityFX, where it is there, if this is the smaller console.
const THE_CHOICE: &str = "80 E1 40 80 F9 01 B9 07 00 00 00 83 D9 00 84 C0 B8 06 00 00 00 0F 45 C1";
const IF_SMALLER: usize = 21;
/// `mov eax, ecx`, as long.
const ALWAYS: [u8; 3] = [0x89, 0xc8, 0x90];
/// Nothing, as long: the choice stays at the game's own upscaler.
const NEVER: [u8; 3] = [0x90; 3];

/// The method: it keeps which console this is and takes one of two scales by it.
const THE_SIZE_TO_DRAW: &str =
    "41 56 56 57 53 48 83 EC 28 44 89 CB 4C 89 C6 48 89 D7 49 89 CE E8 ? ? ? ? 0F B6 C0 41 89 86 90 00 00 00 84 C0";

/// `cmp rax, 1FFFFFh ; jbe over the next ; int3`.
const THE_ROOM_LEFT: &str = "48 3D FF FF 1F 00 76 01 CC";
const JUMP_IF_LITTLE: usize = 6;
const JUMP: u8 = 0xeb;

type PutIntoForce = extern "system" fn(*mut u8, u32) -> usize;
type SizeToDraw = extern "system" fn(*mut c_void, *mut u32, *mut u32, u32, u32);

struct Shown {
    size: Size,
    put_into_force: PutIntoForce,
}

struct Drawn {
    size: Size,
    of: Size,
    size_to_draw: SizeToDraw,
}

static SHOWN: OnceLock<Shown> = OnceLock::new();
static DRAWN: OnceLock<Drawn> = OnceLock::new();

/// Stands in the way of the game's call.
extern "system" fn put_into_force(settings: *mut u8, by_the_player: u32) -> usize {
    let Some(shown) = SHOWN.get() else { return 0 };
    // SAFETY: the game's settings, whose two words for the size its own function reads next.
    unsafe { settings.add(WIDTH_IN_THE_SETTINGS).cast::<[u32; 2]>().write([shown.size.width, shown.size.height]) };
    (shown.put_into_force)(settings, by_the_player)
}

/// Stands in the table of the upscaler's methods. The game's own keeps more than the size.
extern "system" fn size_to_draw(upscaler: *mut c_void, width: *mut u32, height: *mut u32, shown_width: u32, shown_height: u32) {
    let Some(drawn) = DRAWN.get() else { return };
    (drawn.size_to_draw)(upscaler, width, height, shown_width, shown_height);
    // SAFETY: the two places the game's own method has just written.
    unsafe {
        width.write(shown_width * drawn.size.width / drawn.of.width);
        height.write(shown_height * drawn.size.height / drawn.of.height);
    }
}

fn find(what: &str, pattern: &str, code: &[u8]) -> Result<usize, String> {
    Pattern::new(pattern).only_place(code).ok_or_else(|| format!("the picture: {what} is not found once in the game's code"))
}

/// The one word of the game's image that holds `address`.
fn only_word_with(address: u64) -> Option<*mut u8> {
    let mut found = sections_of_the_game().into_iter().filter(|section| section.is_constant).flat_map(|section| {
        // SAFETY: a section of the loaded image that can be read, which nothing writes yet.
        let words = unsafe { std::slice::from_raw_parts(section.at.cast::<u64>(), section.byte_count / 8) };
        words.iter().filter(move |word| **word == address).map(|word| std::ptr::from_ref(word).cast_mut().cast::<u8>())
    });
    match (found.next(), found.next()) {
        (Some(word), None) => Some(word),
        _ => None,
    }
}

/// No thread of the game runs yet. After an error the game must not be started.
pub fn change() -> Result<(), String> {
    let Some(shown) = settings::shown_size() else { return Ok(()) };
    let (code_at, code) = code_of_the_game().ok_or("the picture: the game's image has no code")?;
    let written = |place: usize, bytes: &[u8]| {
        // SAFETY: a place found in the game's code, or in its tables.
        unsafe { write(code_at.add(place), bytes) }.then_some(()).ok_or("the picture: the game's code cannot be written")
    };
    let call = find("the call for the video settings", THE_CALL, code)? + THE_CALL.split(' ').count();
    let function = target(code, call).ok_or("the picture: the call for the video settings leads nowhere")?;
    let settings_read = find("the reading of the video settings", THE_SETTINGS, code)?;
    if !(function..function + NEAR_ITS_BEGINNING).contains(&settings_read) {
        return Err("the picture: the call found is not that for the video settings".into());
    }
    let room_left = find("the check of the room for targets", THE_ROOM_LEFT, code)?;
    // The upscaler's places as well, before anything is written.
    let choice = find("the choice of the upscaler", THE_CHOICE, code)? + IF_SMALLER;
    let upscaler = settings::drawn_size()
        .map(|size| {
            let method = find("the size to draw", THE_SIZE_TO_DRAW, code)?;
            // SAFETY: a place in the code.
            let method = unsafe { code_at.add(method) };
            let entry = only_word_with(method as u64).ok_or("the picture: the size to draw is not in one table")?;
            Ok::<_, String>((size, method, entry))
        })
        .transpose()?;

    let way = way_to(put_into_force as *const c_void).ok_or("the picture: there is no memory near the game's code")?;
    // SAFETY: the function's beginning, with the arguments the call found gives it.
    let game_puts_into_force = unsafe { std::mem::transmute::<*mut u8, PutIntoForce>(code_at.add(function)) };
    let _ = SHOWN.set(Shown { size: shown, put_into_force: game_puts_into_force });
    let to_the_way = distance(code_at as usize + call, way as usize).ok_or("the picture: the way is too long")?;
    written(call, &to_the_way)?;
    written(room_left + JUMP_IF_LITTLE, &[JUMP])?;

    written(choice, if upscaler.is_some() { &ALWAYS } else { &NEVER })?;
    if let Some((size, method, entry)) = upscaler {
        // SAFETY: the method's beginning, with the arguments its callers give it.
        let game_says = unsafe { std::mem::transmute::<*mut u8, SizeToDraw>(method) };
        let _ = DRAWN.set(Drawn { size, of: shown, size_to_draw: game_says });
        // SAFETY: the word of the table that held the method.
        if !unsafe { write(entry, &(size_to_draw as *const c_void as u64).to_le_bytes()) } {
            return Err("the picture: the table of the upscaler's methods cannot be written".into());
        }
    }
    Ok(())
}
