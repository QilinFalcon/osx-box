//! The bytes an archive of the game held, made again from its light pack. Some files of its
//! archives the game reads as they lie there and unpacks itself; where the disk under them was
//! given back the file reads as zeros. The archives were packed by libdeflate at its highest
//! level, which gives the same stream again to the byte.
use crate::{LightPack, Piece};
use std::error::Error;
use std::ops::Range;
use std::sync::{Mutex, PoisonError};

type Failed = Box<dyn Error + Send + Sync>;

const HIGHEST_LEVEL: i32 = 12;
/// The disk is given back in whole blocks of this size.
const BLOCK: u64 = 4096;

/// The stream the archive held for `bytes`.
pub fn stream_of(bytes: &[u8]) -> Result<Vec<u8>, Failed> {
    let level = libdeflater::CompressionLvl::new(HIGHEST_LEVEL).map_err(|why| format!("{why:?}"))?;
    let mut packer = libdeflater::Compressor::new(level);
    let mut stream = vec![0; packer.zlib_compress_bound(bytes.len())];
    let byte_count = packer.zlib_compress(bytes, &mut stream)?;
    stream.truncate(byte_count);
    Ok(stream)
}

/// Whether `bytes`, which lie at `offset` of a file, may be from a block that was given back.
pub fn may_have_a_hole(offset: u64, bytes: &[u8]) -> bool {
    let first = ((BLOCK - offset % BLOCK) as usize).min(bytes.len());
    let (first, others) = bytes.split_at(first);
    std::iter::once(first).chain(others.chunks(BLOCK as usize)).any(|part| !part.is_empty() && part.iter().all(|byte| *byte == 0))
}

/// The pieces of one light pack in their order in the game's file.
pub struct Originals {
    pieces: Vec<Piece>,
    /// The game reads on where it stopped, often in the same stream.
    last: Mutex<Option<(Piece, Vec<u8>)>>,
}

impl Originals {
    pub fn of(light: &LightPack) -> Self {
        let mut pieces = light.pieces();
        pieces.sort_unstable_by_key(|piece| piece.offset);
        Self { pieces, last: Mutex::new(None) }
    }

    fn within(&self, range: Range<u64>) -> impl Iterator<Item = &Piece> {
        let end = |piece: &Piece| piece.offset + u64::from(piece.packed_byte_count);
        let first = self.pieces.partition_point(|piece| end(piece) <= range.start);
        self.pieces[first..].iter().take_while(move |piece| piece.offset < range.end)
    }

    /// Puts what the file held into `bytes`, read at `offset`, wherever a piece has a hole
    /// there; says in how many pieces.
    pub fn fill(&self, light: &LightPack, offset: u64, bytes: &mut [u8]) -> Result<usize, Failed> {
        let mut filled = 0;
        for piece in self.within(offset..offset + bytes.len() as u64) {
            let from = piece.offset.max(offset);
            let to = (piece.offset + u64::from(piece.packed_byte_count)).min(offset + bytes.len() as u64);
            let part = &mut bytes[(from - offset) as usize..(to - offset) as usize];
            if !may_have_a_hole(from, part) {
                continue;
            }
            let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
            if last.as_ref().is_none_or(|(of, _)| of != piece) {
                let mut unpacked = vec![0; piece.byte_count as usize];
                light.give(*piece, &mut unpacked, &mut Vec::new()).map_err(|why| format!("{piece:?}: {why:?}"))?;
                let stream = stream_of(&unpacked)?;
                if stream.len() != piece.packed_byte_count as usize {
                    return Err(format!("{piece:?} does not come out as it was").into());
                }
                *last = Some((*piece, stream));
            }
            let (_, stream) = last.as_ref().ok_or("just made")?;
            part.copy_from_slice(&stream[(from - piece.offset) as usize..(to - piece.offset) as usize]);
            filled += 1;
        }
        Ok(filled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SourceFile;

    #[test]
    fn a_read_over_holes_gets_what_the_file_held() {
        let folder = std::env::temp_dir().join(format!("light-packs-originals-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let light = LightPack::open(&folder, "a.rpf", SourceFile { byte_count: 1, changed_at: 1 }).unwrap();
        // Bytes that pack badly, so that every stream is longer than a block.
        let mut state = 1u32;
        let mut unpacked = |byte_count: usize| -> Vec<u8> {
            let next = || { state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (state >> 24) as u8 };
            std::iter::repeat_with(next).take(byte_count).collect()
        };
        let mut file = vec![7; 100];
        for byte_count in [9000, 65536, 20] {
            let bytes = unpacked(byte_count);
            let stream = stream_of(&bytes).unwrap();
            let piece = Piece { offset: file.len() as u64, packed_byte_count: stream.len() as u32, byte_count: byte_count as u32, packing: 1 };
            light.keep(piece, &bytes).unwrap();
            file.extend(stream);
            file.resize(file.len().next_multiple_of(16), 0);
        }
        let mut with_holes = file.clone();
        with_holes[4096..file.len() / 4096 * 4096].fill(0);
        let originals = Originals::of(&light);
        for (from, to) in [(0, file.len()), (5000, 5010), (4096, 12288), (8000, 60001), (0, 4096)] {
            let mut read = with_holes[from..to].to_vec();
            assert_eq!(may_have_a_hole(from as u64, &read), to > 4096);
            originals.fill(&light, from as u64, &mut read).unwrap();
            assert!(read == file[from..to], "{from}..{to}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
