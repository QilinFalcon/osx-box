//! A texture pack of the game as it lies on the disk (`RENDER-PIPELINE.md` 21.1): a header of 16
//! bytes (`RDS5`, the count of index words), then a word a piece, the last of which only ends.
use crate::texture_index::{self, TextureOfAPack};
use light_packs::Piece;
use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::path::Path;

const HEADER_BYTE_COUNT: u64 = 16;
/// Of the header's second half; above it are marks.
const UNPACKED_BYTE_COUNT: u64 = (1 << 48) - 1;

pub struct TexturePack {
    file: File,
    header: [u8; HEADER_BYTE_COUNT as usize],
    /// A word a piece, and one that only ends the last.
    pub words: Vec<PieceWord>,
    pub pieces: Vec<Piece>,
    /// Where each piece begins in the pack unpacked, and at the end where the last one ends.
    pub begins: Vec<u64>,
    /// Where the index of the textures lies (`texture_index`).
    index_at: u64,
}

fn no_pack(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// Where a piece begins, on the disk in units of 256 bytes and unpacked in pages of 4 KiB, how it
/// is packed, and how many bytes follow it on the disk up to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceWord(pub u64);

const UNPACKED: u64 = 0;
const PACKED_WITH_ZLIB: u64 = 8;

impl PieceWord {
    fn place_on_the_disk(self) -> u64 {
        (self.0 & 0x3ff_ffff) * 256
    }

    pub fn page(self) -> u64 {
        (self.0 >> 30) & 0x3f_ffff
    }

    pub fn beginning_at(self, page: u64) -> Self {
        Self(self.0 & !(0x3f_ffff << 30) | page << 30)
    }

    fn code(self) -> u64 {
        (self.0 >> 26) & 0xf
    }

    /// Named as packed where it is not: the game then asks for the piece, and does not read the
    /// file itself.
    pub fn asked_for(self) -> Self {
        if self.code() == UNPACKED { Self(self.0 | PACKED_WITH_ZLIB << 26) } else { self }
    }

    /// The word of the game's requests for how the piece is packed: bit 0 for zlib, the bits above
    /// it for the number of BCPack's block format.
    fn packing(self) -> io::Result<u32> {
        match self.code() {
            PACKED_WITH_ZLIB => Ok(1),
            number @ 0..=7 => Ok((number as u32) << 1),
            _ => Err(no_pack("a piece is packed in a way no pack of the game uses")),
        }
    }
}

pub fn pieces_of(words: &[PieceWord]) -> io::Result<Vec<Piece>> {
    let sizes = |this: PieceWord, next: PieceWord| {
        let packed = next.place_on_the_disk().checked_sub(this.place_on_the_disk())?.checked_sub(this.0 >> 52)?;
        Some((u32::try_from(packed).ok()?, u32::try_from(next.page().checked_sub(this.page())? * 4096).ok()?))
    };
    let pairs = words.windows(2).map(|pair| (pair[0], pair[1]));
    pairs
        .map(|(this, next)| {
            let (packed_byte_count, byte_count) = sizes(this, next).ok_or_else(|| no_pack("a piece ends before it begins"))?;
            Ok(Piece { offset: this.place_on_the_disk(), packed_byte_count, byte_count, packing: this.packing()? })
        })
        .collect()
}

impl TexturePack {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let mut header = [0; HEADER_BYTE_COUNT as usize];
        file.read_exact_at(&mut header, 0)?;
        if !header.starts_with(b"RDS5") {
            return Err(no_pack("the file does not begin as a texture pack"));
        }
        let word_count = u32::from_le_bytes(header[4..8].try_into().expect("four bytes"));
        let mut index = vec![0; word_count as usize * 8];
        file.read_exact_at(&mut index, HEADER_BYTE_COUNT)?;
        let words: Vec<_> = index.chunks_exact(8).map(|word| PieceWord(u64::from_le_bytes(word.try_into().expect("eight bytes")))).collect();
        let begins = words.iter().map(|word| word.page() * 4096).collect();
        let index_at = (HEADER_BYTE_COUNT + index.len() as u64).next_multiple_of(256);
        Ok(Self { file, header, pieces: pieces_of(&words)?, words, begins, index_at })
    }

    pub fn index(&self) -> io::Result<Vec<TextureOfAPack>> {
        texture_index::read(&self.file, self.index_at)
    }

    /// What the file begins with, up to the names of its textures, with other `words` in place of
    /// its own, as many or fewer, and other `textures`. It is as long as before: where pieces are
    /// fewer the last word, which only ends, stands again.
    pub fn beginning_with(&self, words: &[PieceWord], textures: &[TextureOfAPack]) -> io::Result<Vec<u8>> {
        let end = *words.last().filter(|_| words.len() <= self.words.len()).ok_or_else(|| no_pack("not the pieces of this pack"))?;
        let mut bytes = self.header.to_vec();
        let mut byte_count = u64::from_le_bytes(bytes[8..].try_into().expect("eight bytes"));
        if self.begins.last() != Some(&(byte_count & UNPACKED_BYTE_COUNT)) {
            return Err(no_pack("its header does not say how large the pack is"));
        }
        byte_count = byte_count & !UNPACKED_BYTE_COUNT | end.page() * 4096;
        bytes[8..].copy_from_slice(&byte_count.to_le_bytes());
        let all = words.iter().chain(std::iter::repeat(&end)).take(self.words.len());
        bytes.extend(all.flat_map(|word| word.0.to_le_bytes()));
        let mut index = vec![0; self.index_at as usize - bytes.len() + texture_index::HEADER_BYTE_COUNT + textures.len() * texture_index::TEXTURE_BYTE_COUNT];
        self.file.read_exact_at(&mut index, bytes.len() as u64)?;
        let first = self.index_at as usize - bytes.len() + texture_index::HEADER_BYTE_COUNT;
        for texture in textures {
            let said = [&texture.words[0].to_le_bytes()[..], &texture.words[1].to_le_bytes(), &texture.long.to_le_bytes()].concat();
            let place = first + texture.number * texture_index::TEXTURE_BYTE_COUNT;
            index[place..place + said.len()].copy_from_slice(&said);
        }
        bytes.extend(index);
        Ok(bytes)
    }

    pub fn read(&self, piece: &Piece) -> io::Result<Vec<u8>> {
        let mut packed = vec![0; piece.packed_byte_count as usize];
        self.file.read_exact_at(&mut packed, piece.offset)?;
        Ok(packed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(on_the_disk: u64, code: u64, unpacked: u64, behind: u64) -> PieceWord {
        PieceWord(on_the_disk | code << 26 | unpacked << 30 | behind << 52)
    }

    #[test]
    fn a_piece_ends_where_the_next_begins_less_what_follows_it() {
        let pieces = pieces_of(&[word(4, 8, 0, 56), word(6, 3, 3, 0), word(9, 0, 4, 0)]).unwrap();
        let expected = [
            Piece { offset: 1024, packed_byte_count: 512 - 56, byte_count: 3 * 4096, packing: 1 },
            Piece { offset: 1536, packed_byte_count: 768, byte_count: 4096, packing: 3 << 1 },
        ];
        assert_eq!(pieces, expected);
        assert!(pieces_of(&[word(0, 9, 0, 0), word(1, 0, 1, 0)]).is_err(), "packed as no pack is");
        assert!(pieces_of(&[word(6, 8, 0, 0), word(4, 0, 1, 0)]).is_err(), "it ends before it begins");
    }
}
