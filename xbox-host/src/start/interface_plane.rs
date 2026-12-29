//! The game's interface in a picture of its own beside the scene, as the game has it on the smaller
//! console: the display lays the one over the other. Here the layer does, in the pass that shows
//! the frame. So the game's own pass that lays them together falls away, and a frame made in
//! between is made of the scene alone, with the interface still.
//!
//! The game keeps in its video settings whether there is such a picture and how large it is, and
//! starts its graphics with what they say; on this console they say no. They are written before the
//! game reads them there.
use super::detours::{as_it_was, lead, way_to};
use super::code_of_the_game;
use crate::patterns::Pattern;
use crate::settings;
use std::ffi::c_void;
use std::sync::OnceLock;

/// The function that starts the graphics by the video settings, from its first instruction: eight
/// words kept, `mov rax, [rcx+1F4h] ; mov rsi, rdx ; mov rdi, rcx ; mov [rdx+170h], rax`.
const START_BY_THE_SETTINGS: &str =
    "41 57 41 56 56 57 55 53 48 83 EC 58 48 8B 81 F4 01 00 00 48 89 D6 48 89 CF 48 89 82 70 01 00 00";
/// `push r15 ; push r14 ; push rsi`.
const MOVED_BYTE_COUNT: usize = 5;

/// In the video settings: a byte, then the picture's width and height.
const HAS_A_PICTURE: usize = 0x1e8;
const SIZE_OF_THE_PICTURE: usize = 0x1ec;
/// The width and height the scene is shown in.
const SIZE_SHOWN: usize = 0x204;

type StartByTheSettings = extern "system" fn(*mut u8, *mut c_void);

struct Started {
    /// The size `super::picture` has the game show; none where that is the game's own.
    shown: Option<[u32; 2]>,
    the_games: StartByTheSettings,
}

static STARTED: OnceLock<Started> = OnceLock::new();

/// Stands in the way of the game's function.
extern "system" fn start_by_the_settings(video_settings: *mut u8, start: *mut c_void) {
    let Some(started) = STARTED.get() else { return };
    // SAFETY: the game's video settings, whose words the game's own function reads next.
    unsafe {
        let size = started.shown.unwrap_or_else(|| video_settings.add(SIZE_SHOWN).cast::<[u32; 2]>().read());
        video_settings.add(HAS_A_PICTURE).write(1);
        video_settings.add(SIZE_OF_THE_PICTURE).cast::<[u32; 2]>().write(size);
    }
    (started.the_games)(video_settings, start);
}

/// No thread of the game runs yet.
pub fn change() -> Result<(), String> {
    let (code_at, code) = code_of_the_game().ok_or("the interface's picture: the game's image has no code")?;
    let place = Pattern::new(START_BY_THE_SETTINGS)
        .only_place(code)
        .ok_or("the interface's picture: the start of the graphics is not found once in the game's code")?;
    let no_way = "the interface's picture: the start of the graphics cannot be led here";
    let way = way_to(start_by_the_settings as *const c_void).ok_or(no_way)?;
    // SAFETY: a function of the game's that begins with these whole instructions, which name no
    // address; no thread of the game runs.
    unsafe {
        let at = code_at.add(place);
        let the_games = std::mem::transmute::<*mut u8, StartByTheSettings>(as_it_was(at, MOVED_BYTE_COUNT, None).ok_or(no_way)?);
        let shown = settings::shown_size().map(|size| [size.width, size.height]);
        let _ = STARTED.set(Started { shown, the_games });
        lead(at, way).ok_or(no_way.to_string())
    }
}
