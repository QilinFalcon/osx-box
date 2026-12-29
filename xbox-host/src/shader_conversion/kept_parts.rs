//! Converted programs on the disk, one file a part: the next start makes its pipelines
//! without translating or converting.
use super::part::ConvertedProgram;
use crate::refusals::refuse;
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

#[derive(Debug)]
pub struct KeptParts {
    folder: PathBuf,
    /// Of the files there: the game asks for tens of thousands of pipelines at once.
    keys: RwLock<HashSet<blake3::Hash>>,
}

impl KeptParts {
    pub fn open(folder: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(folder)?;
        let names = std::fs::read_dir(folder)?.filter_map(|file| file.ok()?.file_name().into_string().ok());
        let keys = names.filter_map(|name| blake3::Hash::from_hex(name).ok()).collect();
        Ok(Self { folder: folder.to_path_buf(), keys: RwLock::new(keys) })
    }

    /// Without a look at the disk.
    pub fn has(&self, key: blake3::Hash) -> bool {
        self.keys.read().unwrap_or_else(PoisonError::into_inner).contains(&key)
    }

    fn path(&self, key: blake3::Hash) -> PathBuf {
        self.folder.join(key.to_hex().as_str())
    }

    /// Nothing for a part that was never kept, or whose file is not whole.
    pub fn get(&self, key: blake3::Hash) -> Option<Vec<ConvertedProgram>> {
        let bytes = std::fs::read(self.path(key)).ok()?;
        postcard::from_bytes(&bytes).map_err(|why| refuse("a kept program", why)).ok()
    }

    /// Whole or not at all, also when the run ends while it is written.
    pub fn keep(&self, key: blake3::Hash, programs: &Vec<ConvertedProgram>) {
        let path = self.path(key);
        let beside = path.with_extension("new");
        let written = postcard::to_stdvec(programs).map_err(io::Error::other).and_then(|bytes| std::fs::write(&beside, bytes));
        match written.and_then(|()| std::fs::rename(&beside, &path)) {
            Ok(()) => drop(self.keys.write().unwrap_or_else(PoisonError::into_inner).insert(key)),
            Err(why) => refuse("keeping a converted program", why.kind()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_found_again_and_a_broken_file_is_not_believed() {
        let folder = std::env::temp_dir().join(format!("host-kept-parts-{}", std::process::id()));
        let kept = KeptParts::open(&folder).unwrap();
        let [key, other] = [blake3::hash(b"one"), blake3::hash(b"other")];
        let programs = vec![ConvertedProgram::default(); 2];
        kept.keep(key, &programs);
        let found = [kept.get(key), kept.get(other)];
        let known = [&kept, &KeptParts::open(&folder).unwrap()].map(|kept| [key, other].map(|key| kept.has(key)));
        let whole = std::fs::read(kept.path(key)).unwrap();
        std::fs::write(kept.path(key), &whole[..whole.len() - 1]).unwrap();
        let broken = kept.get(key);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(found, [Some(programs), None]);
        assert_eq!(broken, None);
        assert_eq!(known, [[true, false]; 2]);
    }
}
