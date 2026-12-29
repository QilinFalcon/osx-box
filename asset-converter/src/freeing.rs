//! The disk given back that the game's own file takes for what its light pack holds: those
//! bytes become a hole, which reads as zeros and takes no room. The file keeps its size, its
//! date and all other bytes, which the game still reads there. The way back is
//! `restoring`.
use light_packs::{Lies, LightPack, Piece};
use std::error::Error;
use std::fs::{File, OpenOptions};
use std::io;
use std::ops::Range;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

/// What the file system gives back: whole blocks of this size.
const BLOCK: u64 = 4096;
/// Between two pieces there is at most the padding to a boundary of a texture pack.
const MOST_PADDING: u64 = 256;

pub struct Freeing<'a> {
    file: File,
    changed: SystemTime,
    light: &'a LightPack,
    freed: Mutex<u64>,
    /// Pieces the light pack does not give as they are in the file, those of an earlier run among them.
    not_held: AtomicU64,
}

impl<'a> Freeing<'a> {
    pub fn of(path: &Path, light: &'a LightPack) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        let changed = file.metadata()?.modified()?;
        Ok(Self { file, changed, light, freed: Mutex::new(0), not_held: AtomicU64::new(0) })
    }

    /// Whether the light pack gives `bytes` for `piece`, read back from the disk.
    pub fn is_held(&self, piece: Piece, bytes: &[u8], lies: Lies) -> bool {
        let mut given = vec![0; bytes.len()];
        let is_held = self.light.give(piece, &mut given, &mut Vec::new()) == Ok(lies) && given == bytes;
        self.not_held.fetch_add(u64::from(!is_held), Ordering::Relaxed);
        is_held
    }

    fn is_padding(&self, range: Range<u64>) -> io::Result<bool> {
        let mut bytes = vec![0; (range.end - range.start) as usize];
        self.file.read_exact_at(&mut bytes, range.start)?;
        Ok(bytes.iter().all(|byte| *byte == 0))
    }

    /// Gives back the disk under `pieces`, in their order in the file, each of them found held.
    pub fn free(&self, pieces: &[Piece]) -> Result<(), Box<dyn Error + Send + Sync>> {
        let mut runs: Vec<Range<u64>> = Vec::new();
        for piece in pieces {
            let (from, to) = (piece.offset, piece.offset + u64::from(piece.packed_byte_count));
            match runs.last_mut() {
                Some(run) if from >= run.end && from - run.end <= MOST_PADDING && self.is_padding(run.end..from)? => run.end = to,
                _ => runs.push(from..to),
            }
        }
        for run in runs {
            let (from, to) = (run.start.next_multiple_of(BLOCK), run.end / BLOCK * BLOCK);
            if from < to {
                self.make_a_hole(from..to)?;
                *self.freed.lock().map_err(|_| "a thread has failed")? += to - from;
            }
        }
        // The light pack knows its file by the date.
        self.file.set_modified(self.changed)?;
        Ok(())
    }

    fn make_a_hole(&self, range: Range<u64>) -> io::Result<()> {
        let hole = libc::fpunchhole_t { fp_flags: 0, reserved: 0, fp_offset: range.start as i64, fp_length: (range.end - range.start) as i64 };
        // SAFETY: an open file and a record that outlives the call.
        match unsafe { libc::fcntl(self.file.as_raw_fd(), libc::F_PUNCHHOLE, &hole) } {
            -1 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    }

    /// The bytes given back, and how many pieces were found not held.
    pub fn byte_counts(self) -> (u64, u64) {
        (self.freed.into_inner().unwrap_or_default(), self.not_held.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use light_packs::SourceFile;

    #[test]
    fn only_whole_blocks_of_the_pieces_become_zeros_and_the_file_keeps_its_size_and_date() {
        let folder = std::env::temp_dir().join(format!("light-packs-freeing-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("game.rpf");
        let mut bytes = vec![7_u8; 80_000];
        bytes[30_000..30_010].fill(0);
        std::fs::write(&path, &bytes).unwrap();
        let before = std::fs::metadata(&path).unwrap();
        let light = LightPack::open(&folder.join("light"), "game", SourceFile::of(&before).unwrap()).unwrap();
        let piece = |offset, packed_byte_count| Piece { offset, packed_byte_count, byte_count: 5, packing: 1 };
        // Two with padding between them, and one behind other bytes of the game's.
        let pieces = [piece(10_000, 20_000), piece(30_010, 9_990), piece(40_016, 20_000)];
        light.keep(pieces[0], b"bytes").unwrap();
        let freeing = Freeing::of(&path, &light).unwrap();
        let is_held = |piece, bytes| freeing.is_held(piece, bytes, Lies::AsInTheFile);
        assert!(is_held(pieces[0], b"bytes") && !is_held(pieces[0], b"other") && !is_held(pieces[1], b"bytes"));
        freeing.free(&pieces).unwrap();
        let expected_holes = [12_288..36_864, 40_960..57_344];
        assert_eq!(freeing.byte_counts(), (expected_holes.iter().map(|hole| hole.end - hole.start).sum::<usize>() as u64, 2));
        for hole in expected_holes {
            bytes[hole].fill(0);
        }
        assert!(std::fs::read(&path).unwrap() == bytes);
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), before.modified().unwrap());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
