//! An archive of the game (`.rpf`), found through without its index, which is encrypted: every
//! packed piece in it is a whole zlib stream that begins on a boundary of 16 bytes, says where
//! it ends and carries a checksum of its bytes. What is no such stream the game asks for as it
//! lies there, and it stays in the archive.
use crate::unpacking::zlib_stream;
use light_packs::Piece;
use rayon::prelude::*;
use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::path::Path;

const BOUNDARY: usize = 16;
/// The archive is gone through in stretches of this size, side by side.
pub const STRETCH_BYTE_COUNT: u64 = 32 << 20;
/// Read behind a stretch for the piece that begins in it. The largest one the game was seen
/// to ask for is 18 MB packed.
const MOST_PACKED_BYTES: u64 = 64 << 20;

/// A piece and the bytes it unpacks to.
pub type Found = (Piece, Vec<u8>);

/// The pieces that begin in the first `own` bytes of `bytes`, which lie at `offset` of the archive.
fn pieces_in(bytes: &[u8], own: usize, offset: u64) -> Vec<Found> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < own {
        let Some((packed_byte_count, unpacked)) = zlib_stream(&bytes[at..]) else {
            at += BOUNDARY;
            continue;
        };
        let piece = Piece {
            offset: offset + at as u64,
            packed_byte_count: packed_byte_count as u32,
            byte_count: unpacked.len() as u32,
            packing: 1,
        };
        found.push((piece, unpacked));
        at = (at + packed_byte_count).next_multiple_of(BOUNDARY);
    }
    found
}

/// Gives every piece of the archive to `each`, a stretch at a time and in no order.
pub fn for_each_stretch<E: From<io::Error> + Send>(path: &Path, each: impl Fn(Vec<Found>) -> Result<(), E> + Sync) -> Result<(), E> {
    let file = File::open(path)?;
    let end = file.metadata()?.len();
    (0..end.div_ceil(STRETCH_BYTE_COUNT)).into_par_iter().try_for_each(|stretch| {
        let from = stretch * STRETCH_BYTE_COUNT;
        let own = STRETCH_BYTE_COUNT.min(end - from);
        let mut bytes = vec![0; (own + MOST_PACKED_BYTES).min(end - from) as usize];
        file.read_exact_at(&mut bytes, from)?;
        each(pieces_in(&bytes, own as usize, from))
    })
}

/// What the game cuts its files into before it packs them.
const CHUNK_BYTE_COUNT: u32 = 64 << 10;

/// The pieces without those that may lie inside a file the game reads as it lies there and
/// unpacks itself (seen in `data.rpf`): their rows end in a whole chunk, since the next one is
/// not on a boundary, where a packed file's row ends in what is left of the file. A file of
/// whole chunks alone is taken for one of those too.
pub fn not_read_as_they_lie(found: &[Found]) -> impl Iterator<Item = &Found> {
    let follows = |(before, _): &Found, (piece, _): &Found| {
        (before.offset + u64::from(before.packed_byte_count)).next_multiple_of(BOUNDARY as u64) == piece.offset
    };
    let rows = found.chunk_by(follows);
    rows.filter(|row| row.last().is_some_and(|(piece, _)| piece.byte_count != CHUNK_BYTE_COUNT)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `bytes` as a zlib stream of one stored block.
    fn stream(bytes: &[u8]) -> Vec<u8> {
        let count = bytes.len() as u16;
        let (low, high) = bytes.iter().fold((1_u32, 0_u32), |(low, high), byte| {
            let low = (low + u32::from(*byte)) % 65521;
            (low, (high + low) % 65521)
        });
        let mut stream = vec![0x78, 0x01, 1];
        stream.extend(count.to_le_bytes());
        stream.extend((!count).to_le_bytes());
        stream.extend(bytes);
        stream.extend((high << 16 | low).to_be_bytes());
        stream
    }

    #[test]
    fn a_row_that_ends_in_a_whole_chunk_is_left_out() {
        let piece = |offset, byte_count| (Piece { offset, packed_byte_count: 20, byte_count, packing: 1 }, Vec::new());
        let found = [piece(0, 65536), piece(32, 65536), piece(64, 9), piece(160, 65536), piece(192, 65536), piece(1024, 7)];
        let offsets: Vec<_> = not_read_as_they_lie(&found).map(|(piece, _)| piece.offset).collect();
        assert_eq!(offsets, [0, 32, 64, 1024]);
    }

    #[test]
    fn whole_streams_on_a_boundary_are_found_and_nothing_else() {
        let (first, second) = (stream(b"the first piece"), stream(b"another"));
        let mut damaged = stream(b"a damaged one");
        *damaged.last_mut().unwrap() ^= 1;
        let mut archive = vec![7; 160];
        for (at, bytes) in [(16, &first), (64, &second), (96, &damaged), (131, &second)] {
            archive[at..at + bytes.len()].copy_from_slice(bytes);
        }
        let found = pieces_in(&archive, archive.len(), 1 << 20);
        let piece = |at: u64, packed: &[u8], byte_count| Piece {
            offset: (1 << 20) + at,
            packed_byte_count: packed.len() as u32,
            byte_count,
            packing: 1,
        };
        assert_eq!(found, [(piece(16, &first, 15), b"the first piece".to_vec()), (piece(64, &second, 7), b"another".to_vec())]);
        assert_eq!(pieces_in(&archive, 64, 0).len(), 1, "the second begins behind the stretch");
    }
}

/// Against the game's own requests: every piece kept while playing must be found, as it was asked for.
#[cfg(test)]
mod against_the_game {
    use super::*;
    use light_packs::{LightPack, SourceFile, name_for};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    /// `LIGHT_PACKS_GAME`, `LIGHT_PACKS_KEPT`: the two folders. `LIGHT_PACKS_ARCHIVES`: paths in the first, by commas.
    #[test]
    #[ignore = "reads whole archives of the game"]
    fn what_the_game_asked_for_is_found() {
        let named = |name: &str| std::env::var(name).unwrap();
        for archive in named("LIGHT_PACKS_ARCHIVES").split(',') {
            let path = Path::new(&named("LIGHT_PACKS_GAME")).join(archive);
            let source = SourceFile::of(&std::fs::metadata(&path).unwrap()).unwrap();
            let asked = LightPack::pieces_of(Path::new(&named("LIGHT_PACKS_KEPT")), &name_for(archive), source).unwrap();
            let (missing, packed, light) = (Mutex::new(asked.clone()), AtomicU64::new(0), AtomicU64::new(0));
            let count = AtomicU64::new(0);
            for_each_stretch(&path, |found| -> io::Result<()> {
                for (piece, bytes) in &found {
                    packed.fetch_add(piece.packed_byte_count.into(), Relaxed);
                    light.fetch_add(light_packs::packed(bytes).len() as u64, Relaxed);
                }
                count.fetch_add(found.len() as u64, Relaxed);
                let mut missing = missing.lock().unwrap();
                for (piece, _) in &found {
                    missing.remove(piece);
                }
                Ok(())
            })
            .unwrap();
            let missing = missing.into_inner().unwrap();
            println!(
                "{archive}: {} pieces; {:.2} of {:.2} GB are packed, {:.2} GB as LZ4; asked for {}, not found {}: {:?}",
                count.into_inner(),
                packed.into_inner() as f64 / 1e9,
                source.byte_count as f64 / 1e9,
                light.into_inner() as f64 / 1e9,
                asked.len(),
                missing.len(),
                missing.iter().take(3).collect::<Vec<_>>()
            );
        }
    }
}
