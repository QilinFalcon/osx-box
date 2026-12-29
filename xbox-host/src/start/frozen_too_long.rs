//! The game ends itself when it has shown no frame for about half a minute. Metal holds a frame
//! longer than that while it writes a capture, so a run made for captures keeps the game's own
//! pause of that watch on. No other run does.
use super::code_of_the_game;
use crate::patterns::Pattern;
use crate::settings::captures_are_asked_for;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

/// The watch looks once a second.
const BETWEEN_LOOKS: Duration = Duration::from_millis(250);
/// Where the game ends the watch: `mov [is paused], 0 ; mov [is over], 1 ; mov dword [..], 0`.
const END_THE_WATCH: &str = "C6 05 ? ? ? ? 00 C6 05 ? ? ? ? 01 C7 05 ? ? ? ? 00 00 00 00";
const PAUSE_NAMED: usize = 2;
const NEXT_INSTRUCTION: usize = 7;

pub fn change() -> Result<(), String> {
    if !captures_are_asked_for() {
        return Ok(());
    }
    let (code_at, code) = code_of_the_game().ok_or("the watch for a frozen game: the game's image has no code")?;
    let place = Pattern::new(END_THE_WATCH).only_place(code).ok_or("the watch for a frozen game is not found")?;
    let at = code_at.wrapping_add(place);
    // SAFETY: the instruction found there writes this byte of the game's data, which lives as long as the process.
    let is_paused = unsafe {
        let distance = at.add(PAUSE_NAMED).cast::<i32>().read_unaligned();
        &*at.add(NEXT_INSTRUCTION).offset(distance as isize).cast::<AtomicU8>()
    };
    std::thread::spawn(move || loop {
        is_paused.store(1, Ordering::Relaxed);
        std::thread::sleep(BETWEEN_LOOKS);
    });
    println!("host: made for captures: the game does not end itself when it stands still");
    Ok(())
}
