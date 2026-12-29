//! What the runtime says of the screen.
use super::answers::{Object, interface};
use std::ffi::c_void;

interface!(SCREEN, { 0x20 => turn_on_wide_range });

/// `XDisplayHdrModeResult`.
const IS_ON: u32 = 1;
const STAYS_OFF: u32 = 2;

/// `XDisplayHdrModeInfo`: light in nits, the least, the most, and the most over the whole screen.
/// The game takes it as the player's first choice; what it draws for is set in `wide_range`.
const OF_A_GOOD_TELEVISION: [f32; 3] = [0.001, 1000.0, 1000.0];

/// `XDisplayTryEnableHdrMode`.
extern "system" fn turn_on_wide_range(_: *const Object, _preference: u32, information: *mut c_void) -> u32 {
    if !crate::wide_range::is_shown() {
        return STAYS_OFF;
    }
    if !information.is_null() {
        // SAFETY: the game's room for the answer.
        unsafe { information.cast::<[f32; 3]>().write_unaligned(OF_A_GOOD_TELEVISION) };
    }
    IS_ON
}
