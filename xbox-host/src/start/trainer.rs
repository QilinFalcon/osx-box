//! The trainer menu (F4), a library of the user's, called once in each turn of the game's
//! scripts as soon as there is a player. It draws into a file, which the layer lays over the
//! picture. Its folder is made by the launcher; without one nothing here is done.
use super::controls::{is_the_known_build, take};
use super::detours::way_to;
use super::{image_of_the_game, stand_in};
use crate::input::places::Function;
use crate::settings;
use std::ffi::{CStr, CString, c_char, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

type Turn = extern "system" fn(usize, usize, usize, usize) -> usize;
type Start = extern "system" fn(image: *mut u8, folder: *const c_char) -> i32;
type Goes = extern "system" fn(seconds: f64);
/// Not 0 while the menu needs a script of another program than the one it was called in.
type LooksForAScript = extern "system" fn() -> i32;

/// A turn of the scripts, in the build of `places`.
const TURN: Function = Function {
    at: 0x03de_2550,
    begins: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xd8, 4, 0, 0],
};
/// What keeps the things the running script makes: null for a script without one.
const CONTEXT: Function = Function { at: 0x00a5_4d90, begins: &[0x56, 0x48, 0x83, 0xec, 0x30, 0x48, 0x8d, 0x74, 0x24, 0x2c] };
/// The script function that answers who the player's person is: two words, 0 for nobody.
const PERSON_OF_THE_PLAYER: usize = 0x0450_4480;
/// The menu is not called more often.
const APART: Duration = Duration::from_millis(15);

static AS_IT_WAS: OnceLock<Turn> = OnceLock::new();
static MENU: Mutex<Menu> = Mutex::new(Menu::Waits);

enum Menu {
    /// For a player.
    Waits,
    Goes {
        goes: Goes,
        looks_for_a_script: Option<LooksForAScript>,
        last: Instant,
    },
    CannotStart,
}

/// What a script function is called with.
#[repr(C)]
struct Call {
    given: *mut u64,
    answer: *mut u64,
    given_count: i32,
    _to_eight: i32,
    _rest: [u64; 12],
}

/// Some scripts have nothing that keeps what they make. The game does not look for that: a
/// function that takes a person over fails in their turns, with its lock held.
fn the_script_can_own() -> bool {
    // SAFETY: a function of the known build, called on the thread that runs the scripts.
    let context: extern "system" fn() -> usize = unsafe { std::mem::transmute(image_of_the_game().add(CONTEXT.at)) };
    context() != 0
}

fn there_is_a_player() -> bool {
    let image = image_of_the_game();
    let (mut given, mut answer) = ([0; 16], [0; 4]);
    let mut call = Call { given: given.as_mut_ptr(), answer: answer.as_mut_ptr(), given_count: 0, _to_eight: 0, _rest: [0; 12] };
    // SAFETY: as above.
    unsafe {
        let person: extern "system" fn(*mut Call) = std::mem::transmute(image.add(PERSON_OF_THE_PLAYER));
        person(&mut call);
    }
    answer[..2] != [0, 0]
}

fn start(folder: &Path) -> Result<Menu, String> {
    let library: Vec<u16> = folder.join("menu.dll").as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: a path that ends in 0.
    let library = unsafe { LoadLibraryW(library.as_ptr()) };
    if library.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let find = |name: &CStr| {
        // SAFETY: a loaded library.
        unsafe { GetProcAddress(library, name.as_ptr().cast()) }.ok_or_else(|| format!("it has no {name:?}"))
    };
    // SAFETY: the menu's functions, by its own source.
    let (start, goes) =
        unsafe { (std::mem::transmute::<_, Start>(find(c"menu_start")?), std::mem::transmute::<_, Goes>(find(c"menu_tick")?)) };
    // It puts names right behind the folder's.
    let folder = CString::new(format!("{}/", folder.display())).map_err(|why| why.to_string())?;
    match start(image_of_the_game(), folder.as_ptr()) {
        // SAFETY: as above; an older menu has none.
        0 => {
            let looks = find(c"menu_looks_for_a_script").ok().map(|looks| unsafe { std::mem::transmute::<_, LooksForAScript>(looks) });
            Ok(Menu::Goes { goes, looks_for_a_script: looks, last: Instant::now() })
        }
        other => Err(format!("it answered {other}")),
    }
}

fn go_on() {
    // A turn inside a turn leaves the menu alone.
    let Ok(mut menu) = MENU.try_lock() else { return };
    if !the_script_can_own() {
        return;
    }
    match &mut *menu {
        // The first such turn of a frame is always the same script's, so then every turn counts.
        Menu::Goes { goes, looks_for_a_script, last }
            if last.elapsed() >= APART || looks_for_a_script.is_some_and(|looks| looks() != 0) =>
        {
            let since = last.elapsed().as_secs_f64();
            *last = Instant::now();
            goes(since);
        }
        Menu::Waits if there_is_a_player() => {
            let started = settings::trainer().ok_or_else(|| "it has no folder".to_owned()).and_then(|folder| start(&folder));
            *menu = started.unwrap_or_else(|why| {
                eprintln!("host: the trainer menu does not start: {why}");
                Menu::CannotStart
            });
        }
        _ => {}
    }
}

extern "system" fn turn(a: usize, b: usize, c: usize, d: usize) -> usize {
    stand_in::look();
    if settings::trainer().is_some() {
        go_on();
    }
    AS_IT_WAS.get().map_or(0, |of_the_game| of_the_game(a, b, c, d))
}

/// No thread of the game runs yet.
pub fn change() -> Result<(), String> {
    if settings::trainer().is_none() && !stand_in::is_wanted() {
        return Ok(());
    }
    if !is_the_known_build() {
        eprintln!("host: not the build whose places are known: no trainer menu, and Lucia as she is");
        return Ok(());
    }
    let image = image_of_the_game();
    let as_expected = [TURN, CONTEXT].iter().all(|function| {
        // SAFETY: a place in the image of the known build.
        unsafe { std::slice::from_raw_parts(image.add(function.at), function.begins.len()) == function.begins }
    });
    // SAFETY: the function was looked at, and no thread runs; it gets what its callers give.
    let taken = as_expected.then(|| unsafe {
        take(image.add(TURN.at), TURN.begins, |before| {
            let _ = AS_IT_WAS.set(std::mem::transmute::<*mut u8, Turn>(before));
            way_to(turn as *const c_void)
        })
    });
    taken.flatten().ok_or_else(|| "the trainer menu: a function of the game is not as expected".into())
}
