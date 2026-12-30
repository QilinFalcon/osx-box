//! The water's simulation costs the GPU nothing while no water is drawn. Pass 17 (flow, waves by
//! Fourier transform, foam, what swimming things disturb) is recorded in every frame of play, a
//! millisecond of the GPU, with or without water in sight: the game's switch for it asks only
//! whether the game is paused. The game's update has by then set three bytes: water is on, some
//! of it is in view, and it is to be drawn; its function at +0x2623520 reads the three before it
//! draws the water. While they say that none is drawn, the pass is recorded as ever, with every
//! state, wait and note of the game's, but without its compute dispatches: the simulation
//! stands where it was and goes on when water comes into view.
//!
//! Two shorter ways end the game, both tried: leaving the recording function out (run water-1),
//! and setting the game's own switch "the simulation is off" (runs water-2 and water-3). With
//! either, the game's queues wait for each other's counters of the frame for ever.
//!
//! On since the build `host-lights-gamble` (not flown yet in this form); `HOST_WATER_ALWAYS=1` leaves the
//! game as it was built, way 1 of a trial does too.
use super::detours::{as_it_was, lead, way_to};
use super::image_of_the_game;
use graphics_layer::live::dispatch_functions::{DISPATCHES_LEFT_OUT, leave_out_while};
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// The function that records the simulation, called by the recording of pass 17 (0x140A8DD10):
/// `push rbx ; sub rsp, 20h`, then the question for the game's switch.
const SIMULATION: usize = 0xA8_DDE0;
const AS_BUILT: [u8; 7] = [0x53, 0x48, 0x83, 0xEC, 0x20, 0x80, 0x3D];
const MOVED_BYTE_COUNT: usize = 5;
const WATER_IS_ON: usize = 0x76A_AAB4;
const DRAWN_AT_ALL: usize = 0x76A_AAB5;
const IN_VIEW: usize = 0x76A_AAB6;
/// Frames shown before any work is left out: the start and the load of a save are over, and the
/// simulation has run.
const FRAMES_OF_A_START: u64 = 3000;

type Simulation = unsafe extern "system" fn(u32);
static THE_GAMES: OnceLock<Simulation> = OnceLock::new();
static SAID: AtomicBool = AtomicBool::new(false);

fn water_is_drawn() -> bool {
    let image = image_of_the_game();
    // SAFETY: three bytes of the game's data, which its update writes; a late byte costs a frame.
    unsafe { *image.add(WATER_IS_ON) == 1 && *image.add(IN_VIEW) == 1 && *image.add(DRAWN_AT_ALL) != 0 }
}

extern "system" fn simulation(view: u32) {
    let the_games = *THE_GAMES.get().expect("led here only after this was set");
    let as_built = water_is_drawn()
        || graphics_layer::frame_book::frames_shown() < FRAMES_OF_A_START
        || graphics_layer::frame_book::trial::way() == 1;
    if as_built {
        // SAFETY: the game's own function with what the game gave.
        return unsafe { the_games(view) };
    }
    let before = DISPATCHES_LEFT_OUT.load(Ordering::Relaxed);
    // SAFETY: as above.
    leave_out_while(|| unsafe { the_games(view) });
    if !SAID.swap(true, Ordering::Relaxed) {
        let count = DISPATCHES_LEFT_OUT.load(Ordering::Relaxed) - before;
        eprintln!("host: no water is drawn: {count} dispatches of its simulation are left out, said once");
    }
}

/// The ocean's waves (0x140E12E00, called by the recording at 0x140C4CE60): gradients and
/// extra data of three cascades and their smaller pictures, 19 dispatches a frame. The function
/// is two calls, `sub rsp, 28h ; call +0xE12EF0 ; nop ; add rsp, 28h ; jmp +0xE12E20`; both are
/// called from here as they are.
const OCEAN: usize = 0xE1_2E00;
const OCEAN_AS_BUILT: [u8; 9] = [0x48, 0x83, 0xEC, 0x28, 0xE8, 0xE7, 0x00, 0x00, 0x00];
const OCEAN_FIRST: usize = 0xE1_2EF0;
const OCEAN_SECOND: usize = 0xE1_2E20;
static OCEAN_SAID: AtomicBool = AtomicBool::new(false);

extern "system" fn ocean() {
    let image = image_of_the_game();
    // SAFETY: two functions of the game that take nothing, called in the game's order.
    let the_games = || unsafe {
        std::mem::transmute::<*mut u8, unsafe extern "system" fn()>(image.add(OCEAN_FIRST))();
        std::mem::transmute::<*mut u8, unsafe extern "system" fn()>(image.add(OCEAN_SECOND))();
    };
    let as_built = water_is_drawn()
        || graphics_layer::frame_book::frames_shown() < FRAMES_OF_A_START
        || graphics_layer::frame_book::trial::way() == 1;
    if as_built {
        return the_games();
    }
    let before = DISPATCHES_LEFT_OUT.load(Ordering::Relaxed);
    leave_out_while(the_games);
    let count = DISPATCHES_LEFT_OUT.load(Ordering::Relaxed) - before;
    // Its first calls record nothing (run gamble-3 said 0): said at the first that does.
    if count != 0 && !OCEAN_SAID.swap(true, Ordering::Relaxed) {
        eprintln!("host: no water is drawn: {count} dispatches of the ocean's waves are left out, said once");
    }
}

fn change_the_ocean() -> Result<(), String> {
    if std::env::var_os("HOST_OCEAN_ALWAYS").is_some() {
        return Ok(());
    }
    // SAFETY: inside the game's image.
    let at = unsafe { image_of_the_game().add(OCEAN) };
    // SAFETY: nine bytes of the game's code.
    if unsafe { std::slice::from_raw_parts(at, OCEAN_AS_BUILT.len()) } != OCEAN_AS_BUILT {
        eprintln!("host: the ocean's waves are not where they were looked for: left as they are");
        return Ok(());
    }
    let no_way = "the ocean's waves cannot be led here";
    let way = way_to(ocean as *const c_void).ok_or(no_way)?;
    // SAFETY: the function is called only at its start, nothing of it is called again from
    // here, and no thread of the game runs.
    unsafe { lead(at, way).ok_or(no_way.to_string()) }
}

/// No thread of the game runs yet.
pub fn change() -> Result<(), String> {
    if std::env::var_os("HOST_WATER_ALWAYS").is_some() {
        return Ok(());
    }
    change_the_ocean()?;
    // SAFETY: inside the game's image.
    let at = unsafe { image_of_the_game().add(SIMULATION) };
    // SAFETY: seven bytes of the game's code.
    if unsafe { std::slice::from_raw_parts(at, AS_BUILT.len()) } != AS_BUILT {
        eprintln!("host: the water's simulation is not where it was looked for: left as it is");
        return Ok(());
    }
    let no_way = "the water's simulation cannot be led here";
    let way = way_to(simulation as *const c_void).ok_or(no_way)?;
    // SAFETY: the first two instructions are whole, five bytes, name no address and are not
    // jumped to; no thread of the game runs.
    unsafe {
        let the_games = std::mem::transmute::<*mut u8, Simulation>(as_it_was(at, MOVED_BYTE_COUNT, None).ok_or(no_way)?);
        let _ = THE_GAMES.set(the_games);
        lead(at, way).ok_or(no_way.to_string())
    }
}
