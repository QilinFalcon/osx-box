//! Light above the desktop's white (`hdr` in `settings.toml`): the game draws for this screen, not
//! for a television whose picture would be corrected afterwards.
//!
//! The game's last program lays its picture out as `black + scale * (light - black)`, bends what
//! is near the peak and encodes it (BT.2100 PQ). Its curve ends at the peak, and the scale is
//! the white of paper by what the curve makes of it. So two numbers of the game's say it all:
//! - the peak: the brightest the screen shows now, in the light the picture was made for;
//! - the white of paper: the game's own for that peak and the player's slider, by what the
//!   desktop's white is in the window's layer and what it stands for in the picture.
//!
//! The brightest light then comes out at the screen's most and nothing is cut off or done twice.
//! The game takes both from the player's settings as well, so they are looked at again and again.
use super::code_of_the_game;
use crate::patterns::Pattern;
use crate::wide_range::{is_shown, is_worth_a_change, paper_for, peak_for, read_headroom};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const BETWEEN_LOOKS: Duration = Duration::from_millis(100);
/// `push rsi ; sub rsp, 30h ; lea eax, [rcx-10001] ; cmp eax, -10000 ; jb ; mov [the peak], ecx`:
/// sets the peak, and the white of paper by it and the slider.
const SET_THE_PEAK: &str = "56 48 83 EC 30 8D 81 EF D8 FF FF 3D F0 D8 FF FF 72 42 89 0D";
const PEAK_NAMED: usize = 20;
/// `cmp [the least], ecx ; ja ; cmp [the most], ecx ; jb ; mov [the white of paper], ecx ; jmp`.
const SET_THE_PAPER: &str = "39 0D ? ? ? ? 77 13 39 0D ? ? ? ? 72 0B 89 0D ? ? ? ? E9 ? ? ? ? C3";
const PAPER_NAMED: usize = 18;

type SetNits = extern "system" fn(u32);

struct OfTheGame {
    set_the_peak: SetNits,
    set_the_paper: SetNits,
    peak: &'static AtomicU32,
    paper: &'static AtomicU32,
}

fn follow_the_screen(game: &OfTheGame) {
    let mut set = None;
    loop {
        std::thread::sleep(BETWEEN_LOOKS);
        let Some(headroom) = read_headroom() else { continue };
        let peak = peak_for(headroom.now);
        let now = (game.peak.load(Ordering::Relaxed), game.paper.load(Ordering::Relaxed));
        if set == Some(now) && !is_worth_a_change(now.0, peak) {
            continue;
        }
        (game.set_the_peak)(peak.round() as u32);
        let the_games = game.paper.load(Ordering::Relaxed);
        (game.set_the_paper)(paper_for(the_games));
        set = Some((game.peak.load(Ordering::Relaxed), game.paper.load(Ordering::Relaxed)));
        println!("host: light {:.2} times the desktop's white: the game draws for {:?}", headroom.now, set);
    }
}

/// The word an instruction at `named` tells by its distance from the next instruction.
///
/// # Safety
/// `named` is the distance in an instruction of the game's that ends behind it, to a word of its data.
unsafe fn word_named_at(named: *const u8) -> &'static AtomicU32 {
    // SAFETY: as the caller says.
    unsafe { &*named.add(4).offset(named.cast::<i32>().read_unaligned() as isize).cast::<AtomicU32>() }
}

/// No thread of the game runs yet.
pub fn change() -> Result<(), String> {
    if !is_shown() {
        return Ok(());
    }
    let (code_at, code) = code_of_the_game().ok_or("the wide range: the game's image has no code")?;
    let place = |pattern: &str, what: &str| {
        let place = Pattern::new(pattern).only_place(code);
        place.map(|place| code_at.wrapping_add(place)).ok_or_else(|| format!("the wide range: {what} is not found"))
    };
    let peak = place(SET_THE_PEAK, "what sets the peak")?;
    let paper = place(SET_THE_PAPER, "what sets the white of paper")?;
    // SAFETY: functions of the game that take a number and only write numbers of its own, and the
    // words two of their instructions write.
    let game = unsafe {
        OfTheGame {
            set_the_peak: std::mem::transmute::<*mut u8, SetNits>(peak),
            set_the_paper: std::mem::transmute::<*mut u8, SetNits>(paper),
            peak: word_named_at(peak.add(PEAK_NAMED)),
            paper: word_named_at(paper.add(PAPER_NAMED)),
        }
    };
    std::thread::spawn(move || follow_the_screen(&game));
    Ok(())
}
