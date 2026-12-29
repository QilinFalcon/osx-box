//! A place in the game's code, found by the instructions that stand there: no address of the
//! game is written down anywhere.

/// Bytes in hexadecimal, `?` for one that differs from build to build.
pub struct Pattern(Vec<Option<u8>>);

impl Pattern {
    pub fn new(text: &str) -> Self {
        Self(text.split_whitespace().map(|byte| u8::from_str_radix(byte, 16).ok()).collect())
    }

    /// The only place in `code` where it stands.
    pub fn only_place(&self, code: &[u8]) -> Option<usize> {
        let is_here = |bytes: &[u8]| self.0.iter().zip(bytes).all(|(asked, byte)| asked.is_none_or(|asked| asked == *byte));
        let mut places = code.windows(self.0.len()).enumerate().filter(|(_, bytes)| is_here(bytes));
        match (places.next(), places.next()) {
            (Some((place, _)), None) => Some(place),
            _ => None,
        }
    }
}

/// Where the `call` or `jmp` whose distance is at `place` leads, as a place in the same code.
pub fn target(code: &[u8], place: usize) -> Option<usize> {
    let distance = i32::from_le_bytes(code.get(place..place + 4)?.try_into().ok()?);
    place.checked_add(4)?.checked_add_signed(distance as isize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_found_where_it_is_the_only_one() {
        let code = [0x90, 0xe8, 2, 0, 0, 0, 0xc3, 0xcc, 0x33, 0xc0, 0xc3];
        assert_eq!(Pattern::new("E8 ? ? 00").only_place(&code), Some(1));
        assert_eq!(target(&code, 2), Some(8));
        assert_eq!(Pattern::new("C3").only_place(&code), None);
        assert_eq!(Pattern::new("CD ?").only_place(&code), None);
    }
}
