//! What is seen of the player: a thread of ours looks at the Mac's controllers, at the mouse
//! and at what the game says the player does; the game's window tells of the keys.
use super::bindings::Bindings;
use super::camera::Camera;
use super::history::History;
use super::keys::{ALT, ESCAPE, LEFT_BUTTON};
use super::last_used::LastUsed;
use super::messages::Heard;
use super::player::{Memory, Player};
use super::steering::{Steering, together};
use crate::native::enter;
use crate::prompts::look::Look;
use crate::refusals::refuse;
use host_native::{Controller, Entry, HoldPointer, MOST_CONTROLLERS, ReadControllers, ReadMemory, TakeMovement};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// A controller sends its state 250 times a second.
const BETWEEN_LOOKS: Duration = Duration::from_millis(4);
const LOOKS_FOR_EACH_AT_THE_GAME: u32 = 5;
/// The map goes on once in a frame.
const MAP_STAYS_OPEN: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Seen {
    controllers: [Controller; MOST_CONTROLLERS],
    steering: Steering,
    pub history: History,
    /// The mouse is the game's, after a click into its window.
    holds_the_pointer: bool,
    player: Player,
    last_used: LastUsed,
    /// Points the mouse went, for the report.
    way: f64,
}

struct Game {
    image: u64,
    map_went_on: &'static AtomicU32,
}

static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(Mutex::default);
static CAMERA: LazyLock<Mutex<Camera>> = LazyLock::new(Mutex::default);
static GAME: OnceLock<Game> = OnceLock::new();

pub fn seen() -> MutexGuard<'static, Seen> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn camera() -> MutexGuard<'static, Camera> {
    CAMERA.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Seen {
    fn write_down(&mut self) {
        self.history.see(now(), super::scripted::over(together(&self.controllers, self.steering.controller())));
    }
}

/// In microseconds, for the readings.
pub fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}

pub fn steer_with(bindings: Bindings) {
    seen().steering = Steering::with(bindings);
}

pub fn bindings() -> Bindings {
    seen().steering.bindings().clone()
}

/// Where the game's image lies, and what counts the frames of its map.
pub fn know_the_game(image: u64, map_went_on: &'static AtomicU32) {
    let _ = GAME.set(Game { image, map_went_on });
}

/// How far the mouse turns this camera of the game.
pub fn turn_for(asking: u64) -> [f32; 2] {
    camera().give(asking, Instant::now())
}

pub fn narrowed(angle: f32) -> f32 {
    camera().narrowed(angle)
}

/// Not where the native half cannot, which is said each time.
fn asked<Words>(entry: Entry, what: &'static str, words: &mut Words) -> bool {
    // SAFETY: each caller gives the words of its entry.
    let done = unsafe { enter(entry, words) };
    if !done {
        refuse(what, "the native half did not answer");
    }
    done
}

fn read_the_game(at: u64, out: &mut [u8]) -> bool {
    let mut words = ReadMemory { at, byte_count: out.len() as u64, out: out.as_mut_ptr().expose_provenance() as u64 };
    // SAFETY: the words of the entry, with room for its answer; no memory there is an answer.
    unsafe { enter(Entry::ReadMemory, &mut words) }
}

/// One thread looks, again and again.
struct Looking {
    count: u32,
    map_count: u32,
    map_seen: Option<Instant>,
    before: Instant,
    player: Player,
}

impl Looking {
    fn at_the_game(&mut self) {
        let Some(game) = GAME.get() else { return };
        let map_count = game.map_went_on.load(Ordering::Relaxed);
        if map_count != self.map_count {
            (self.map_count, self.map_seen) = (map_count, Some(Instant::now()));
        }
        let map_is_open = self.map_seen.is_some_and(|seen| seen.elapsed() < MAP_STAYS_OPEN);
        self.player = Memory { image: game.image, read: &read_the_game }.player(map_is_open);
    }

    fn look(&mut self) {
        let mut controllers = [Controller::default(); MOST_CONTROLLERS];
        let mut words = ReadControllers { out: (&raw mut controllers) as u64 };
        let mut movement = TakeMovement::default();
        if !asked(Entry::ReadControllers, "the Mac's controllers", &mut words)
            || !asked(Entry::TakeMovement, "the Mac's mouse", &mut movement)
        {
            return;
        }
        if self.count.is_multiple_of(LOOKS_FOR_EACH_AT_THE_GAME) {
            self.at_the_game();
        }
        self.count = self.count.wrapping_add(1);
        let since = self.before.elapsed();
        self.before = Instant::now();
        let listens = camera().is_asked(self.before);

        let mut seen = seen();
        seen.controllers = controllers;
        seen.player = self.player;
        let moved = if seen.holds_the_pointer { movement.points } else { [0.0; 2] };
        let way = moved[0].hypot(moved[1]);
        seen.way += way;
        if way > 0.0 {
            seen.last_used.keys();
        }
        seen.last_used.see(controllers);
        Look::of(self.player, seen.last_used.is_a_controller).show();
        let turned = seen.steering.step(moved.map(|points| points as f32), since, self.player, listens);
        seen.write_down();
        let zoom = seen.steering.zoom();
        drop(seen);
        let mut camera = camera();
        camera.turn(turned);
        camera.zoom = zoom;
    }
}

/// The first look is over when this returns; the thread ends with the process.
pub fn begin() {
    let mut looking = Looking { count: 0, map_count: 0, map_seen: None, before: Instant::now(), player: Player::default() };
    looking.look();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(BETWEEN_LOOKS);
            looking.look();
        }
    });
}

fn hold_the_pointer(is_held: bool) {
    asked(Entry::HoldPointer, "the pointer", &mut HoldPointer { is_held: is_held.into() });
}

/// A message of the game's window. Each key makes a reading at once: the game takes all the
/// messages of a frame together, and a key may be pressed and released in one.
pub fn hear(message: u32, first: usize, second: isize) {
    let Some(heard) = Heard::of(message, first, second) else { return };
    let mut seen = seen();
    let held = seen.holds_the_pointer;
    match heard {
        // The click that catches the pointer does nothing else.
        Heard::Pressed(LEFT_BUTTON) if !held => seen.holds_the_pointer = true,
        Heard::Pressed(key) if key.is_of_the_mouse() && !held => {}
        Heard::Pressed(ESCAPE) if held && seen.steering.is_pressed(ALT) => {
            seen.holds_the_pointer = false;
            seen.steering.let_go();
        }
        Heard::Pressed(key) => {
            seen.last_used.keys();
            seen.steering.press(key);
        }
        Heard::Released(key) => seen.steering.release(key),
        Heard::Wheel { is_up } if held => seen.steering.turn_wheel(is_up),
        Heard::Wheel { .. } => {}
        Heard::AnotherWindow => {
            seen.holds_the_pointer = false;
            seen.steering.let_go();
        }
    }
    seen.write_down();
    let holds = seen.holds_the_pointer;
    drop(seen);
    if holds != held {
        hold_the_pointer(holds);
    }
}

/// What the player was seen to do last, and the readings the game could take, with how often it
/// did; nothing where another thread holds them.
pub fn report() -> String {
    let Ok(seen) = SEEN.try_lock() else { return String::new() };
    let listens = CAMERA.try_lock().is_ok_and(|camera| camera.is_asked(Instant::now()));
    let Seen { player, holds_the_pointer, way, history, .. } = &*seen;
    format!(
        "{player:?}; the prompts show: {:?}; the game holds the pointer: {holds_the_pointer}; the mouse went {way:.0} points at a sensitivity of {:.2}; the camera asks for them: {listens}\n{}",
        Look::now(),
        seen.steering.bindings().mouse.sensitivity,
        history.told()
    )
}
