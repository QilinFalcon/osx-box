//! Saves the user made on the host before this one, copied once, when this one has none yet.
//! They are only read.
//!
//! As they were found: a folder for each container, its name before a `~`; in it a folder `v`
//! with a number for each version that is kept; in that a file `manifest` with the names of
//! the container, of what the user sees and of the blobs, and each blob in a file called by
//! its place in that list.
use super::{Container, Saves};
use std::ffi::OsStr;
use std::io;
use std::path::Path;

/// Texts, each behind its length.
fn texts(mut bytes: &[u8]) -> Option<Vec<String>> {
    let mut texts = Vec::new();
    while !bytes.is_empty() {
        let (count, others) = bytes.split_first_chunk()?;
        let (text, others) = others.split_at_checked(u32::from_le_bytes(*count) as usize)?;
        texts.push(String::from_utf8(text.to_vec()).ok()?);
        bytes = others;
    }
    Some(texts)
}

fn container(folder: &Path) -> io::Result<(String, Container)> {
    let version = |name: &OsStr| name.to_str()?.strip_prefix('v')?.parse::<u64>().ok();
    let versions = std::fs::read_dir(folder)?.filter_map(|file| Some((version(&file.as_ref().ok()?.file_name())?, file.ok()?.path())));
    let (_, last) = versions.max().ok_or_else(|| io::Error::other("it has no version"))?;
    let texts = texts(&std::fs::read(last.join("manifest"))?).ok_or_else(|| io::Error::other("its manifest is not whole"))?;
    let [name, display_name, blobs @ ..] = &texts[..] else { return Err(io::Error::other("its manifest has no names")) };
    let blob = |(place, name): (usize, &String)| Ok((name.clone(), std::fs::read(last.join(place.to_string()))?));
    let blobs = blobs.iter().enumerate().map(blob).collect::<io::Result<_>>()?;
    Ok((name.clone(), Container { display_name: display_name.clone(), blobs }))
}

/// Copies every container in `from`; says how many.
pub fn copy(from: &Path, saves: &Saves) -> io::Result<usize> {
    let mut count = 0;
    for folder in std::fs::read_dir(from)? {
        let folder = folder?.path();
        if folder.is_dir() {
            let named = |why: io::Error| io::Error::new(why.kind(), format!("{}: {why}", folder.display()));
            let (name, found) = container(&folder).map_err(named)?;
            saves.update(&name, |container| *container = found).map_err(named)?;
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_version_is_copied() {
        let folder = std::env::temp_dir().join(format!("host-saves-before-{}", std::process::id()));
        let text = |text: &str| [&(text.len() as u32).to_le_bytes()[..], text.as_bytes()].concat();
        for (version, data) in [("v9", "old"), ("v10", "new")] {
            let version = folder.join("from/Player~123").join(version);
            std::fs::create_dir_all(&version).unwrap();
            std::fs::write(version.join("manifest"), ["Player", "The player", "Data", "Header"].map(text).concat()).unwrap();
            std::fs::write(version.join("0"), data).unwrap();
            std::fs::write(version.join("1"), "head").unwrap();
        }
        let saves = Saves::open(&folder.join("to")).unwrap();
        let count = copy(&folder.join("from"), &saves).unwrap();
        let (container, _) = saves.read("Player").unwrap().unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((count, container.display_name.as_str()), (1, "The player"));
        assert_eq!((container.blobs["Data"].as_slice(), container.blobs["Header"].as_slice()), (&b"new"[..], &b"head"[..]));
        assert_eq!(texts(&[9, 0, 0, 0, 65]), None);
    }
}
