//! What the messages of the game's window say of the keys and the mouse's buttons.
use super::keys::Key;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEWHEEL, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

pub enum Heard {
    Pressed(Key),
    Released(Key),
    /// One step of the mouse's wheel.
    Wheel {
        is_up: bool,
    },
    AnotherWindow,
}

impl Heard {
    /// `first` and `second` are the message's two words.
    pub fn of(message: u32, first: usize, second: isize) -> Option<Self> {
        // The place of the key; those of the number pad and the like are told apart by a bit.
        const IS_ANOTHER: isize = 1 << 24;
        let place = (second >> 16 & 0xff) as u32;
        let key = || Key::at_place(place).filter(|_| second & IS_ANOTHER == 0).unwrap_or(Key(first as u16));
        let button = |low: usize| Key([0x01, 0x02, 0x04][low]);
        // The number of the fourth or fifth button, or the way of the wheel.
        let high = (first >> 16) as u16;
        let side = || Key(if high == 1 { 0x05 } else { 0x06 });
        Some(match message {
            WM_KEYDOWN | WM_SYSKEYDOWN => Self::Pressed(key()),
            WM_KEYUP | WM_SYSKEYUP => Self::Released(key()),
            WM_LBUTTONDOWN => Self::Pressed(button(0)),
            WM_LBUTTONUP => Self::Released(button(0)),
            WM_RBUTTONDOWN => Self::Pressed(button(1)),
            WM_RBUTTONUP => Self::Released(button(1)),
            WM_MBUTTONDOWN => Self::Pressed(button(2)),
            WM_MBUTTONUP => Self::Released(button(2)),
            WM_XBUTTONDOWN => Self::Pressed(side()),
            WM_XBUTTONUP => Self::Released(side()),
            WM_MOUSEWHEEL => Self::Wheel { is_up: high as i16 > 0 },
            WM_KILLFOCUS => Self::AnotherWindow,
            _ => return None,
        })
    }
}

/// F3 goes down; Windows says so again and again while it is held.
pub fn turns_the_panel(message: u32, first: usize, second: isize) -> bool {
    const F3: usize = 0x72;
    const WAS_DOWN: isize = 1 << 30;
    message == WM_KEYDOWN && first == F3 && second & WAS_DOWN == 0
}

/// F10 goes down: the frames between are made another way (`start::with_the_layer::the_next_way_of_frames_between`).
pub fn turns_the_frames_between(message: u32, first: usize, second: isize) -> bool {
    const F10: usize = 0x79;
    const WAS_DOWN: isize = 1 << 30;
    matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN) && first == F10 && second & WAS_DOWN == 0
}

/// With ALT held Windows would open the window's menu, which stops the game's loop, or go to
/// another window. Only Alt+F4 is left to it.
pub fn is_kept_from_windows(message: u32, first: usize) -> bool {
    const F4: usize = 0x73;
    matches!(message, WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR) && first != F4
}
