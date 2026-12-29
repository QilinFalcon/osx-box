//! Every pipeline is built once, before the player plays, and its finished code kept: found again it
//! takes 0.05 ms, built in a draw 80 ms and more. This is the account of what is still to be built.
use super::known_keys::{Key, KnownKeys};
use std::collections::HashSet;
use std::io;
use std::path::Path;

#[derive(Debug)]
pub struct BuiltAhead {
    /// Their code is on the disk.
    kept: KnownKeys,
    to_build: HashSet<Key>,
    /// Built in this run, and not yet known to be on the disk.
    built: HashSet<Key>,
}

impl BuiltAhead {
    /// `is_whole` is false when some of the code on the disk was lost: all is looked at again,
    /// and what is still there is found and not built.
    pub fn open(path: &Path, is_whole: bool) -> io::Result<Self> {
        if !is_whole && path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(Self { kept: KnownKeys::open(path)?, to_build: HashSet::new(), built: HashSet::new() })
    }

    /// Whether the one who asks is to build it. Many ask for the same.
    pub fn is_to_be_built(&mut self, key: Key) -> bool {
        !self.kept.contains(key) && !self.built.contains(&key) && self.to_build.insert(key)
    }

    pub fn is_built(&mut self, key: Key) {
        self.to_build.remove(&key);
        self.built.insert(key);
    }

    /// The game has let go of it before it was built.
    pub fn is_not_wanted(&mut self, key: Key) {
        self.to_build.remove(&key);
    }

    /// Built in this run, and all that are built or to be built in it.
    pub fn progress(&self) -> (usize, usize) {
        (self.built.len(), self.built.len() + self.to_build.len())
    }

    /// When nothing is left to build: what was built and is to be written to the disk now.
    pub fn finished(&mut self) -> Option<HashSet<Key>> {
        (self.to_build.is_empty() && !self.built.is_empty()).then(|| std::mem::take(&mut self.built))
    }

    pub fn are_kept(&mut self, keys: &HashSet<Key>) -> io::Result<()> {
        keys.iter().try_for_each(|key| self.kept.note(*key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_built_once_and_known_in_the_next_run_unless_code_was_lost() {
        let path = std::env::temp_dir().join(format!("host-built-ahead-{}", std::process::id()));
        let mut ahead = BuiltAhead::open(&path, true).unwrap();
        assert_eq!([1, 2, 1, 3].map(|key| ahead.is_to_be_built(key)), [true, true, false, true]);
        ahead.is_built(1);
        assert!(ahead.finished().is_none() && !ahead.is_to_be_built(1));
        ahead.is_built(2);
        ahead.is_not_wanted(3);
        let keys = ahead.finished().unwrap();
        assert_eq!(keys, HashSet::from([1, 2]));
        ahead.are_kept(&keys).unwrap();
        assert!(ahead.finished().is_none());
        let next = [1, 2, 3].map(|key| BuiltAhead::open(&path, true).unwrap().is_to_be_built(key));
        let after_a_loss = BuiltAhead::open(&path, false).unwrap().is_to_be_built(1);
        std::fs::remove_file(&path).unwrap();
        assert_eq!((next, after_a_loss), ([false, false, true], true));
    }
}
