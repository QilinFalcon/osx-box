//! The threads the game makes, heard at the one function that makes them all (`THREAD_MAKE`):
//! each begins in code of the layer, which gives it its name for the tools that look at threads.
//!
//! Their priorities stay the game's: limits of time or a raise for the threads that build a
//! frame's lists made the frames less even, and lowering the workers changed nothing that could
//! be told from chance (docs/todo.md, the hook on the maker of threads).
use super::answering::LocatedGame;
use crate::takeover::Seam;
use std::sync::{Mutex, OnceLock, PoisonError};

/// The seam of the game's function that makes a thread.
pub const THREAD_MAKE: &str = "thread_make";

/// function, its argument, bytes of stack, priority, cores it may run on, name, a flag.
type ThreadMake = extern "system" fn(ThreadFunction, usize, usize, u32, u32, u32, usize) -> isize;
type ThreadFunction = extern "system" fn(usize);

/// WRITTEN DOWN, NOT DERIVED: what the function gives back where no thread was made.
const NOT_MADE: isize = -1;

static GAMES_MAKE: OnceLock<ThreadMake> = OnceLock::new();
/// The system's number of each thread that has begun and not ended, with its name.
static THREADS: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

pub fn known() -> Vec<(u32, String)> {
    THREADS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The number the game keeps for a name.
const fn number_of(name: &str) -> u32 {
    let (bytes, mut number, mut index) = (name.as_bytes(), 0u32, 0);
    while index < bytes.len() {
        number = number.wrapping_add(bytes[index].to_ascii_lowercase() as u32);
        number = number.wrapping_add(number << 10);
        number ^= number >> 6;
        index += 1;
    }
    number = number.wrapping_add(number << 3);
    number ^= number >> 11;
    number.wrapping_add(number << 15)
}

/// The game's names of the threads that build a frame's lists beside the one named "render".
const KNOWN: [&str; 6] = ["render", "Subrender:00", "Subrender:01", "Subrender:02", "Subrender:03", "Subrender:04"];

/// WRITTEN DOWN, NOT DERIVED: the workers have no name, and this priority, which no other thread has.
const PRIORITY_OF_A_WORKER: u32 = 2;

fn name_for_the_tools(name: u32, priority: u32) -> String {
    if name == 0 && priority == PRIORITY_OF_A_WORKER {
        return "game worker".to_string();
    }
    let known = KNOWN.into_iter().find(|known| number_of(known) == name);
    known.map_or_else(|| format!("game {name:08x}"), str::to_string)
}

struct Begins {
    function: ThreadFunction,
    argument: usize,
    name: u32,
    priority: u32,
}

extern "system" fn thread_begins(begins: usize) {
    // SAFETY: `thread_make` made this for this one thread, which runs this once.
    let Begins { function, argument, name, priority } = *unsafe { Box::from_raw(begins as *mut Begins) };
    let (number, name) = (crate::platform::system::number_of_this_thread(), name_for_the_tools(name, priority));
    if let Some(started) = crate::platform::start::started() {
        started.queue.library().a_thread_begins(&name);
    }
    THREADS.lock().unwrap_or_else(PoisonError::into_inner).push((number, name));
    function(argument);
    THREADS.lock().unwrap_or_else(PoisonError::into_inner).retain(|(ended, _)| *ended != number);
}

extern "system" fn thread_make(
    function: ThreadFunction,
    argument: usize,
    stack: usize,
    priority: u32,
    cores: u32,
    name: u32,
    flag: usize,
) -> isize {
    let the_games_code = GAMES_MAKE.get().expect("the seam is routed here only after this was set");
    let begins = Box::into_raw(Box::new(Begins { function, argument, name, priority }));
    let made = the_games_code(thread_begins, begins as usize, stack, priority, cores, name, flag);
    if made == NOT_MADE {
        // SAFETY: no thread was made that could take it.
        drop(unsafe { Box::from_raw(begins) });
    }
    made
}

/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of `THREAD_MAKE` in it.
pub unsafe fn route(game: &LocatedGame<'_>, seam: &Seam) -> Result<(), String> {
    if game.discovery.is_look_alike(THREAD_MAKE) {
        return Err(format!("{THREAD_MAKE} is one of several functions of the same shape"));
    }
    // SAFETY: the seam keeps the way into the game's own function, which takes these seven words
    // (read in the one build).
    let the_games_code = unsafe { std::mem::transmute::<usize, ThreadMake>(seam.original()) };
    GAMES_MAKE.set(the_games_code).map_err(|_| "routed before".to_string())?;
    seam.route_to(thread_make as ThreadMake as *const () as usize);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_the_number_the_game_keeps_for_it_in_any_case_of_letters() {
        assert_eq!(number_of("render"), 0x08ee_0c0f);
        assert_eq!(number_of("Render"), number_of("render"));
    }

    #[test]
    fn a_worker_is_known_by_its_priority_and_by_having_no_name() {
        assert_eq!(name_for_the_tools(0, PRIORITY_OF_A_WORKER), "game worker");
        assert_eq!(name_for_the_tools(0, 0), "game 00000000");
        assert_eq!(name_for_the_tools(number_of("subrender:03"), PRIORITY_OF_A_WORKER), "Subrender:03");
    }
}
