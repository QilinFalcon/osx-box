//! Which console the game takes itself to be on. It asks once, by a function of its own that reads
//! `ConsoleMode` under `Software\Microsoft\Windows NT\CurrentVersion\OEM` in the registry: 0x60 is the Series S
//! (6), 0x64 the Series X (7), no such value 1. Wine has none, and the game is then the Series X in all it does.
//!
//! The Series S has 10 GB where the Series X has 16, and the game's own sizes of memory follow (68 places ask,
//! nearly all of them for a size; `docs/todo.md`, "Series X or S"): in the world its pool of physical pages is
//! 4.0 GiB in place of 6.2 and its commits 3.1 in place of 4.9 (run memory-s-1, 30 Dec 2026). With
//! `HOST_CONSOLE=s` the function answers 6 at once, for a Mac with less memory than the larger console.
use super::{image_of_the_game, write};

/// `mov [rsp+20h], rbx ; push rdi ; sub rsp, 30h ; xor edi, edi ; lea r8, [rsp+50h]`.
const THE_KIND: usize = 0x55D_EB88;
const AS_BUILT: [u8; 17] = [0x48, 0x89, 0x5C, 0x24, 0x20, 0x57, 0x48, 0x83, 0xEC, 0x30, 0x33, 0xFF, 0x4C, 0x8D, 0x44, 0x24, 0x50];
/// `mov eax, 6 ; ret`.
const THE_SMALLER: [u8; 6] = [0xB8, 0x06, 0x00, 0x00, 0x00, 0xC3];

/// No thread of the game runs yet.
pub fn change() -> Result<(), String> {
    if !crate::settings::smaller_console() {
        return Ok(());
    }
    // SAFETY: inside the game's image.
    let at = unsafe { image_of_the_game().add(THE_KIND) };
    // SAFETY: seventeen bytes of the game's code.
    if unsafe { std::slice::from_raw_parts(at, AS_BUILT.len()) } != AS_BUILT {
        return Err("the game's question for its console is not where it was looked for".into());
    }
    // SAFETY: the start of a function, which nothing runs yet; what is written is a whole function.
    if !unsafe { write(at, &THE_SMALLER) } {
        return Err("the game's question for its console cannot be written".into());
    }
    eprintln!("host: the game is told it runs on the smaller console (Series S)");
    Ok(())
}
