//! Instructions of the console's processor (Zen 2) that the emulator does not know, in the
//! game's code: `monitorx` and `mwaitx`, by which a thread sleeps until a line of memory is
//! written or a time is over. Waking early is allowed, and the game looks again each time, so
//! a short pause is a right answer. Both are as long as what takes their place.
//!
//! The rest of what the game uses beyond x86-64's third level (`clzero`, `clwb`, `insertq`, the
//! ones for ciphers and long numbers) the emulator knows; the trial runs them. Two more it does
//! not know, `rdpru` and `rdtscp`, are not in the game.
use iced_x86::{Decoder, DecoderOptions, Mnemonic};

/// An entry of the image's table of functions (`IMAGE_RUNTIME_FUNCTION_ENTRY`), by offsets in
/// the image. They stand in the order of their places.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Function {
    pub begins: u32,
    pub ends: u32,
    pub _unwinding: u32,
}

const PAUSE: [u8; 3] = [0xf3, 0x90, 0x90];
const NOTHING: [u8; 3] = [0x0f, 0x1f, 0x00];

fn instead_of(bytes: &[u8]) -> Option<(Mnemonic, [u8; 3])> {
    match bytes {
        [0x0f, 0x01, 0xfa] => Some((Mnemonic::Monitorx, NOTHING)),
        [0x0f, 0x01, 0xfb] => Some((Mnemonic::Mwaitx, PAUSE)),
        _ => None,
    }
}

/// Whether the instruction at `place` in `code` is one, and not the end of another: read from
/// where the function begins, or from behind the last one for code that is in none.
fn is_an_instruction(what: Mnemonic, place: usize, code: &[u8], code_begins: u32, functions: &[Function]) -> bool {
    let at = code_begins + place as u32;
    let before = functions[..functions.partition_point(|function| function.begins <= at)].last();
    let begins = before.map_or(code_begins, |function| if at < function.ends { function.begins } else { function.ends });
    let begins = begins.max(code_begins) - code_begins;
    let mut decoder = Decoder::with_ip(64, &code[begins as usize..], begins.into(), DecoderOptions::NONE);
    let there = decoder.iter().find(|instruction| instruction.ip() >= place as u64);
    there.is_some_and(|instruction| instruction.ip() == place as u64 && instruction.mnemonic() == what)
}

/// Where in `code`, which begins at that offset in the image, something else has to stand.
pub fn replacements(code: &[u8], code_begins: u32, functions: &[Function]) -> Vec<(usize, [u8; 3])> {
    let found = code.windows(3).enumerate().filter_map(|(place, bytes)| Some((place, instead_of(bytes)?)));
    found
        .filter(|(place, (what, _))| is_an_instruction(*what, *place, code, code_begins, functions))
        .map(|(place, (_, bytes))| (place, bytes))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_instructions_are_replaced() {
        #[rustfmt::skip]
        let code = [
            // A function: a call whose distance ends like `mwaitx`, then the pair.
            0xe8, 0x46, 0x0f, 0x01, 0xfb, 0x0f, 0x01, 0xfa, 0x0f, 0x01, 0xfb, 0xc3,
            // Behind it, in no function: a stop, then one more.
            0xcc, 0x0f, 0x01, 0xfb, 0xc3,
        ];
        let functions = [Function { begins: 0x1000, ends: 0x100c, _unwinding: 0 }];
        assert_eq!(replacements(&code, 0x1000, &functions), [(5, NOTHING), (8, PAUSE), (13, PAUSE)]);
    }
}
