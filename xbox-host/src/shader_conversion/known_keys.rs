//! Pipelines that are remembered over runs, one file of keys: those the game has drawn with, and
//! those whose finished code is on the disk.
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

/// Tells a pipeline from any other, in every run: a hash of its description.
pub type Key = u128;

const KEY_BYTE_COUNT: usize = size_of::<Key>();

#[derive(Debug)]
pub struct KnownKeys {
    keys: HashSet<Key>,
    file: File,
}

impl KnownKeys {
    pub fn open(path: &Path) -> io::Result<Self> {
        let bytes = match std::fs::read(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            read => read?,
        };
        let (keys, rest) = bytes.as_chunks::<KEY_BYTE_COUNT>();
        let file = File::options().create(true).append(true).open(path)?;
        // A run that ended while it wrote leaves a part of a key.
        file.set_len((bytes.len() - rest.len()) as u64)?;
        Ok(Self { keys: keys.iter().map(|key| Key::from_le_bytes(*key)).collect(), file })
    }

    pub fn contains(&self, key: Key) -> bool {
        self.keys.contains(&key)
    }

    /// Remembered from now on.
    pub fn note(&mut self, key: Key) -> io::Result<()> {
        if self.keys.insert(key) { self.file.write_all(&key.to_le_bytes()) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_known_in_the_next_run_even_after_one_that_ended_while_it_wrote() {
        let path = std::env::temp_dir().join(format!("host-known-keys-{}", std::process::id()));
        let mut first = KnownKeys::open(&path).unwrap();
        [7, 9, 7].into_iter().for_each(|key| first.note(key).unwrap());
        first.file.write_all(&[1, 2, 3]).unwrap();
        let mut second = KnownKeys::open(&path).unwrap();
        second.note(11).unwrap();
        let third = KnownKeys::open(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!([7, 8, 9, 11].map(|key| third.contains(key)), [true, false, true, true]);
        assert_eq!(third.keys.len(), 3);
    }
}
