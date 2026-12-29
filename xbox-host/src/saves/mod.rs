//! The user's saves, in the console's words: containers with a name each, and in them blobs
//! with names. A container is one file, so an update of several blobs is there whole or not
//! at all, also when the Mac stops in the middle of it.
pub mod of_the_host_before;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Container {
    pub display_name: String,
    pub blobs: BTreeMap<String, Vec<u8>>,
}

impl Container {
    pub fn byte_count(&self) -> usize {
        self.blobs.values().map(Vec::len).sum()
    }
}

/// What a file holds: the hash of the container's bytes, then the bytes.
type Written = ([u8; 32], Vec<u8>);

const EXTENSION: &str = "save";

pub struct Saves {
    folder: PathBuf,
    /// One update at a time: each begins with what the one before has left.
    updating: Mutex<()>,
}

/// The names the console allows. They are the names of our files.
pub fn is_a_name(name: &str) -> bool {
    let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.');
    (1..=255 - EXTENSION.len() - 1).contains(&name.len()) && !name.starts_with('.') && name.bytes().all(is_allowed)
}

impl Saves {
    pub fn open(folder: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(folder)?;
        Ok(Self { folder: folder.to_path_buf(), updating: Mutex::default() })
    }

    fn path(&self, name: &str) -> io::Result<PathBuf> {
        is_a_name(name).then(|| self.folder.join(format!("{name}.{EXTENSION}"))).ok_or(ErrorKind::InvalidInput.into())
    }

    /// The names of all containers, in order.
    pub fn names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for file in std::fs::read_dir(&self.folder)? {
            let path = file?.path();
            if path.extension() == Some(OsStr::new(EXTENSION)) {
                names.extend(path.file_stem().and_then(OsStr::to_str).map(str::to_owned));
            }
        }
        names.sort_unstable();
        Ok(names)
    }

    /// The container and when it was last written; nothing where there is none.
    pub fn read(&self, name: &str) -> io::Result<Option<(Container, SystemTime)>> {
        let path = self.path(name)?;
        let bytes = match std::fs::read(&path) {
            Err(why) if why.kind() == ErrorKind::NotFound => return Ok(None),
            bytes => bytes?,
        };
        let (hash, packed): Written = postcard::from_bytes(&bytes).map_err(io::Error::other)?;
        if *blake3::hash(&packed).as_bytes() != hash {
            return Err(io::Error::other("its bytes are not those that were written"));
        }
        Ok(Some((postcard::from_bytes(&packed).map_err(io::Error::other)?, path.metadata()?.modified()?)))
    }

    /// Changes a container, or begins one. Comes back when it is on the disk.
    pub fn update(&self, name: &str, change: impl FnOnce(&mut Container)) -> io::Result<()> {
        let _one = self.updating.lock().unwrap_or_else(PoisonError::into_inner);
        let mut container = self.read(name)?.map(|(container, _)| container).unwrap_or_default();
        change(&mut container);
        let packed = postcard::to_stdvec(&container).map_err(io::Error::other)?;
        let written: Written = (*blake3::hash(&packed).as_bytes(), packed);
        let path = self.path(name)?;
        let beside = path.with_extension("new");
        let mut file = File::create(&beside)?;
        file.write_all(&postcard::to_stdvec(&written).map_err(io::Error::other)?)?;
        file.sync_all()?;
        std::fs::rename(beside, path)
    }

    pub fn delete(&self, name: &str) -> io::Result<()> {
        let _one = self.updating.lock().unwrap_or_else(PoisonError::into_inner);
        match std::fs::remove_file(self.path(name)?) {
            Err(why) if why.kind() == ErrorKind::NotFound => Ok(()),
            done => done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_leaves_what_it_does_not_name_and_a_damaged_save_is_not_given() {
        let folder = std::env::temp_dir().join(format!("host-saves-{}", std::process::id()));
        let saves = Saves::open(&folder).unwrap();
        let write = |blob: &str, bytes: &[u8]| {
            let (blob, bytes) = (blob.to_owned(), bytes.to_vec());
            saves.update("SARC0001", |container| _ = container.blobs.insert(blob, bytes)).unwrap();
        };
        write("Save Game Header", b"head");
        write("Save Game Data", b"old");
        write("Save Game Data", b"data");
        let (container, _) = saves.read("SARC0001").unwrap().unwrap();
        let names = saves.names().unwrap();
        let path = saves.path("SARC0001").unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::write(&path, bytes).unwrap();
        let damaged = saves.read("SARC0001");
        saves.delete("SARC0001").unwrap();
        let deleted = saves.read("SARC0001").unwrap();
        let outside = saves.read("../SARC0001");
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(
            (container.blobs["Save Game Header"].as_slice(), container.blobs["Save Game Data"].as_slice()),
            (&b"head"[..], &b"data"[..])
        );
        assert_eq!((names, deleted), (vec!["SARC0001".to_owned()], None));
        assert!(damaged.is_err() && outside.is_err());
    }
}
