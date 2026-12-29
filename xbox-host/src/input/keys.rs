//! The keys of the keyboard and the buttons of the mouse, by the names the player writes in
//! `controls.toml` and the numbers Windows gives them (`VK_...`). A key that writes something is
//! named by what it writes on an American keyboard: its place counts, so that W A S D lie under
//! the same fingers on every keyboard.
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct Key(pub u16);

pub const ALT: Key = Key(0x12);
pub const ESCAPE: Key = Key(0x1B);
pub const LEFT_BUTTON: Key = Key(0x01);
pub const RIGHT_BUTTON: Key = Key(0x02);
pub const MIDDLE_BUTTON: Key = Key(0x04);

/// Letters, digits and F1 to F24 are not here: their numbers follow one another.
const NAMES: [(&str, u16); 47] = [
    ("MOUSE1", 0x01),
    ("MOUSE2", 0x02),
    ("MOUSE3", 0x04),
    ("MOUSE4", 0x05),
    ("MOUSE5", 0x06),
    ("BACKSPACE", 0x08),
    ("TAB", 0x09),
    ("ENTER", 0x0D),
    ("SHIFT", 0x10),
    ("CTRL", 0x11),
    ("ALT", 0x12),
    ("CAPSLOCK", 0x14),
    ("ESC", 0x1B),
    ("SPACE", 0x20),
    ("PAGEUP", 0x21),
    ("PAGEDOWN", 0x22),
    ("END", 0x23),
    ("HOME", 0x24),
    ("LEFT", 0x25),
    ("UP", 0x26),
    ("RIGHT", 0x27),
    ("DOWN", 0x28),
    ("INSERT", 0x2D),
    ("DELETE", 0x2E),
    ("NUM0", 0x60),
    ("NUM1", 0x61),
    ("NUM2", 0x62),
    ("NUM3", 0x63),
    ("NUM4", 0x64),
    ("NUM5", 0x65),
    ("NUM6", 0x66),
    ("NUM7", 0x67),
    ("NUM8", 0x68),
    ("NUM9", 0x69),
    ("NUMADD", 0x6B),
    ("NUMSUBTRACT", 0x6D),
    (";", 0xBA),
    ("=", 0xBB),
    (",", 0xBC),
    ("-", 0xBD),
    (".", 0xBE),
    ("/", 0xBF),
    ("`", 0xC0),
    ("[", 0xDB),
    ("\\", 0xDC),
    ("]", 0xDD),
    ("'", 0xDE),
];

/// The places of those that write something, as keyboards number them, from the first in a row on.
const ROWS: [(u32, &[u8]); 4] =
    [(0x02, b"1234567890\xbd\xbb"), (0x10, b"QWERTYUIOP\xdb\xdd"), (0x1e, b"ASDFGHJKL\xba\xde\xc0"), (0x2b, b"\xdcZXCVBNM\xbc\xbe\xbf")];

impl Key {
    /// The key at a place, unless it writes nothing.
    pub fn at_place(place: u32) -> Option<Self> {
        let in_row = |(first, keys): &(u32, &[u8])| keys.get(place.checked_sub(*first)? as usize).copied();
        ROWS.iter().find_map(in_row).map(|key| Self(key.into()))
    }

    pub fn place(self) -> Option<u32> {
        ROWS.iter().find_map(|(first, keys)| Some(first + keys.iter().position(|key| u16::from(*key) == self.0)? as u32))
    }

    /// The buttons that mean something of their own on the map.
    pub fn is_of_the_mouse(self) -> bool {
        (0x01..=0x06).contains(&self.0)
    }
}

impl TryFrom<String> for Key {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        const F1: u16 = 0x70;
        let name = name.to_ascii_uppercase();
        if let [one @ (b'A'..=b'Z' | b'0'..=b'9')] = name.as_bytes() {
            return Ok(Self((*one).into()));
        }
        let of_a_row = name.strip_prefix('F').and_then(|number| number.parse().ok()).filter(|number| (1..=24).contains(number));
        let named = || NAMES.iter().find(|(known, _)| *known == name).map(|(_, key)| *key);
        of_a_row.map(|number: u16| F1 + number - 1).or_else(named).map(Self).ok_or_else(|| format!("there is no key {name}"))
    }
}

/// The keys that are down.
#[derive(Clone, Debug, Default)]
pub struct Pressed(BTreeSet<Key>);

impl Pressed {
    /// False for a key that is down already: Windows says so again and again while it is held.
    pub fn press(&mut self, key: Key) -> bool {
        self.0.insert(key)
    }

    pub fn release(&mut self, key: Key) {
        self.0.remove(&key);
    }

    pub fn release_all(&mut self) {
        self.0.clear();
    }

    /// Only those that `may` be used.
    pub fn those(&self, may: impl Fn(Key) -> bool) -> Self {
        Self(self.0.iter().copied().filter(|key| may(*key)).collect())
    }

    pub fn has(&self, key: Key) -> bool {
        self.0.contains(&key)
    }

    /// -1 for a key of `less`, 1 for one of `more`.
    pub fn along(&self, less: &[Key], more: &[Key]) -> f32 {
        f32::from(self.any(more)) - f32::from(self.any(less))
    }

    pub fn any(&self, keys: &[Key]) -> bool {
        keys.iter().any(|key| self.has(*key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_that_writes_has_a_place_of_its_own() {
        let named = |name: &str| Key::try_from(name.to_owned()).unwrap();
        let places = [
            ("1", 0x02),
            ("=", 0x0d),
            ("q", 0x10),
            ("]", 0x1b),
            ("a", 0x1e),
            (";", 0x27),
            ("`", 0x29),
            ("\\", 0x2b),
            ("z", 0x2c),
            ("/", 0x35),
        ];
        for (name, place) in places {
            assert_eq!((named(name).place(), Key::at_place(place)), (Some(place), Some(named(name))), "{name}");
        }
        assert_eq!((0..0x100).filter_map(Key::at_place).filter(|key| key.place().and_then(Key::at_place) == Some(*key)).count(), 47);
        // Shift, Enter and the pause between the rows.
        assert!([0x2a, 0x1c, 0x1d, 0x0f].into_iter().all(|place| Key::at_place(place).is_none()));
        assert_eq!(named("TAB").place(), None);
    }
}
