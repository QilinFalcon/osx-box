//! The way back from `freeing`, for archives: the bytes the game's file held are written into it
//! again (`light_packs::originals`). A texture pack has no way back but another copy.
use light_packs::{LightPack, Piece, originals::stream_of};
use rayon::prelude::*;
use std::error::Error;
use std::fs::OpenOptions;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Writes every one of `pieces` again that has a hole in it, and says how many. What the holes
/// left of a stream has to be what is made again, or nothing of it is written.
pub fn restore(path: &Path, light: &LightPack, pieces: &[Piece]) -> Result<u64, Box<dyn Error + Send + Sync>> {
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    let changed = file.metadata()?.modified()?;
    let restored = AtomicU64::new(0);
    let done = pieces.par_iter().try_for_each_init(Vec::new, |room, piece| {
        let mut stands = vec![0; piece.packed_byte_count as usize];
        file.read_exact_at(&mut stands, piece.offset)?;
        if crate::unpacking::zlib_stream(&stands).is_some_and(|(byte_count, _)| byte_count == stands.len()) {
            return Ok(());
        }
        let mut bytes = vec![0; piece.byte_count as usize];
        light.give(*piece, &mut bytes, room).map_err(|why| format!("{piece:?}: {why:?}"))?;
        let stream = stream_of(&bytes)?;
        let is_what_was = stream.len() == stands.len() && stands.iter().zip(&stream).all(|(stands, made)| *stands == 0 || stands == made);
        if !is_what_was {
            return Err(format!("{piece:?} does not come out as it was").into());
        }
        file.write_all_at(&stream, piece.offset)?;
        restored.fetch_add(1, Ordering::Relaxed);
        Ok(())
    });
    // The light pack knows its file by the date.
    file.set_modified(changed)?;
    done.map(|()| restored.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::for_each_stretch;

    #[test]
    #[ignore = "reads LIGHT_PACKS_ARCHIVE, an archive of the game nothing of which is freed"]
    fn every_stream_of_an_archive_comes_out_as_it_is() {
        let path = std::env::var("LIGHT_PACKS_ARCHIVE").unwrap();
        let file = std::fs::File::open(&path).unwrap();
        let (tried, other) = (AtomicU64::new(0), AtomicU64::new(0));
        for_each_stretch(Path::new(&path), |found| {
            for (piece, bytes) in found {
                let mut stands = vec![0; piece.packed_byte_count as usize];
                file.read_exact_at(&mut stands, piece.offset)?;
                tried.fetch_add(1, Ordering::Relaxed);
                other.fetch_add(u64::from(stream_of(&bytes)? != stands), Ordering::Relaxed);
            }
            Ok::<_, Box<dyn Error + Send + Sync>>(())
        })
        .unwrap();
        println!("{path}: {tried:?} streams, {other:?} other than they were");
        assert_eq!(other.into_inner(), 0);
    }
}
