//! What the player's keyboard has written on a key.
use super::keys::Key;

/// `at_place` is the number Windows gives the key at a place of this keyboard, `written` what
/// that key writes; both answer 0 for nothing.
fn printed_by(key: Key, at_place: impl Fn(u32) -> u32, written: impl Fn(u32) -> u32) -> Option<char> {
    /// The key alone writes an accent, which goes on the next letter.
    const IS_AN_ACCENT: u32 = 1 << 31;
    match at_place(key.place()?) {
        0 => None,
        // On a French keyboard the digits need Shift, and still they are what the key is called.
        digit @ 0x30..=0x39 => char::from_u32(digit),
        here => char::from_u32(written(here) & !IS_AN_ACCENT).filter(|letter| !letter.is_control()),
    }
}

#[cfg(windows)]
pub fn printed(key: Key) -> Option<char> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MAPVK_VSC_TO_VK, MapVirtualKeyW};
    // SAFETY: asks for numbers.
    let asked = |what| move |code| unsafe { MapVirtualKeyW(code, what) };
    printed_by(key, asked(MAPVK_VSC_TO_VK), asked(MAPVK_VK_TO_CHAR))
}

/// In the tests on the Mac: an American keyboard.
#[cfg(not(windows))]
pub fn printed(key: Key) -> Option<char> {
    printed_by(key, american, written_by_an_american)
}

#[cfg(not(windows))]
fn american(place: u32) -> u32 {
    Key::at_place(place).map_or(0, |key| key.0.into())
}

#[cfg(not(windows))]
fn written_by_an_american(key: u32) -> u32 {
    const SIGNS: [(u32, char); 11] = [
        (0xba, ';'),
        (0xbb, '='),
        (0xbc, ','),
        (0xbd, '-'),
        (0xbe, '.'),
        (0xbf, '/'),
        (0xc0, '`'),
        (0xdb, '['),
        (0xdc, '\\'),
        (0xdd, ']'),
        (0xde, '\''),
    ];
    SIGNS.iter().find(|(sign, _)| *sign == key).map_or(key, |(_, written)| u32::from(*written))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_french_keyboard_has_other_letters_in_the_same_places() {
        let at_place = |place| match place {
            0x10 => u32::from(b'A'),
            0x11 => u32::from(b'Z'),
            0x1e => u32::from(b'Q'),
            0x1a => 0xdd,
            0x32 => 0xbc,
            0x35 => 0,
            other => american(other),
        };
        let written = |key| if key == 0xdd { 1 << 31 | u32::from('^') } else { written_by_an_american(key) };
        let printed = |name: &str| printed_by(Key::try_from(name.to_owned()).unwrap(), at_place, written);
        assert_eq!(["W", "A", "S", "Q", "M", "[", "1"].map(printed), ['Z', 'Q', 'S', 'A', ',', '^', '1'].map(Some));
        assert_eq!([printed("/"), printed("TAB")], [None; 2]);
    }
}
