//! One light pack: its pieces, found by what the game asks for, read by many and added to by one.
use crate::packers::{self, Packed, Packer, packed};
use std::collections::{HashMap, HashSet};
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError, RwLock};
use std::time::UNIX_EPOCH;
use xxhash_rust::xxh3::xxh3_64;

/// A piece as the game asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Piece {
    pub offset: u64,
    pub packed_byte_count: u32,
    pub byte_count: u32,
    /// The game's word for how the piece is packed in its file.
    pub packing: u32,
}

/// What tells a file of the game from another of its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceFile {
    pub byte_count: u64,
    pub changed_at: u64,
}

impl SourceFile {
    pub fn of(file: &Metadata) -> io::Result<Self> {
        let since = file.modified()?.duration_since(UNIX_EPOCH).map_err(io::Error::other)?;
        Ok(Self { byte_count: file.len(), changed_at: since.as_secs() })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum NotGiven {
    NotHeld,
    /// The bytes on the disk are not those that were kept: the piece is held no longer.
    Damaged,
}

/// How the bytes kept for a piece lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lies {
    AsInTheFile,
    /// The textures that begin in the piece have their levels in rows, and not in the console's
    /// blocks (`in_rows` of the converter).
    InRows,
    /// As Metal keeps the levels of a sparse texture (`in_tiles` of the converter).
    InTiles,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Kept {
    at: u64,
    byte_count: u32,
    hash: u64,
    lies: Lies,
    /// Of no meaning for a piece kept as it is.
    packer: Packer,
}

const MARK: [u8; 8] = *b"LIGHTPK1";
const HEADER_BYTE_COUNT: usize = 24;
const RECORD_BYTE_COUNT: usize = 40;
/// Windows lets one read at a time through a handle.
const READER_COUNT: usize = 8;

fn header(source: SourceFile) -> [u8; HEADER_BYTE_COUNT] {
    let mut header = [0; HEADER_BYTE_COUNT];
    header[..8].copy_from_slice(&MARK);
    header[8..16].copy_from_slice(&source.byte_count.to_le_bytes());
    header[16..].copy_from_slice(&source.changed_at.to_le_bytes());
    header
}

/// Beside the game's word for the packing, which has four bits.
const LIES: [(u32, Lies); 2] = [(1 << 31, Lies::InRows), (1 << 30, Lies::InTiles)];
const PACKING: u32 = 0xf;
/// The piece was packed by the second packer (`packers`). A record without the bit is of the first, as every
/// record was before there were two: so an older pack reads as it did.
const SECOND_PACKER: u32 = 1 << 29;

fn record(piece: Piece, kept: Kept) -> [u8; RECORD_BYTE_COUNT] {
    let mut record = [0; RECORD_BYTE_COUNT];
    record[..8].copy_from_slice(&piece.offset.to_le_bytes());
    let is_packed = kept.byte_count < piece.byte_count;
    let packer = if is_packed && kept.packer == Packer::LzBitmap { SECOND_PACKER } else { 0 };
    let packing = piece.packing | packer | LIES.iter().find(|(_, lies)| *lies == kept.lies).map_or(0, |(bit, _)| *bit);
    for (place, word) in [(8, piece.packed_byte_count), (12, piece.byte_count), (16, packing), (20, kept.byte_count)] {
        record[place..place + 4].copy_from_slice(&word.to_le_bytes());
    }
    record[24..32].copy_from_slice(&kept.at.to_le_bytes());
    record[32..].copy_from_slice(&kept.hash.to_le_bytes());
    record
}

fn read_record(record: &[u8]) -> (Piece, Kept) {
    let word = |place: usize| u32::from_le_bytes(record[place..place + 4].try_into().expect("four bytes"));
    let long = |place: usize| u64::from_le_bytes(record[place..place + 8].try_into().expect("eight bytes"));
    let piece = Piece { offset: long(0), packed_byte_count: word(8), byte_count: word(12), packing: word(16) & PACKING };
    let lies = LIES.iter().find(|(bit, _)| word(16) & bit != 0).map_or(Lies::AsInTheFile, |(_, lies)| *lies);
    let packer = if word(16) & SECOND_PACKER != 0 { Packer::LzBitmap } else { Packer::Lz4 };
    (piece, Kept { at: long(24), byte_count: word(20), hash: long(32), lies, packer })
}

#[cfg(unix)]
fn read_at(file: &File, bytes: &mut [u8], offset: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, bytes, offset)
}

#[cfg(windows)]
fn read_at(file: &File, mut bytes: &mut [u8], mut offset: u64) -> io::Result<()> {
    while !bytes.is_empty() {
        match std::os::windows::fs::FileExt::seek_read(file, bytes, offset)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            count => {
                bytes = &mut bytes[count..];
                offset += count as u64;
            }
        }
    }
    Ok(())
}

struct End {
    pieces: File,
    records: File,
    at: u64,
}

pub struct LightPack {
    held: RwLock<HashMap<Piece, Kept>>,
    readers: Vec<File>,
    next_reader: AtomicUsize,
    end: Mutex<End>,
}

impl LightPack {
    /// The light pack `name` in `folder`, begun where there is none. One made from another file
    /// than `source` is an error and stays as it is: what it holds may be nowhere else (`freeing`).
    pub fn open(folder: &Path, name: &str, source: SourceFile) -> io::Result<Self> {
        std::fs::create_dir_all(folder)?;
        let (pieces_path, records_path) = (folder.join(format!("{name}.pieces")), folder.join(format!("{name}.records")));
        let mut written = Vec::new();
        if let Ok(mut file) = File::open(&records_path) {
            file.read_to_end(&mut written)?;
        }
        let opened = |path: &Path| OpenOptions::new().append(true).create(true).open(path);
        let (mut records, pieces) = (opened(&records_path)?, opened(&pieces_path)?);
        let mut held = HashMap::new();
        if written.get(..HEADER_BYTE_COUNT) == Some(&header(source)) {
            let piece_byte_count = pieces.metadata()?.len();
            let all = written[HEADER_BYTE_COUNT..].chunks_exact(RECORD_BYTE_COUNT).map(read_record);
            // A record is of use only with its bytes: the Mac may have stopped between the two.
            held.extend(all.filter(|(_, kept)| kept.at.checked_add(kept.byte_count.into()).is_some_and(|end| end <= piece_byte_count)));
            // Half a record at the end would put all behind it out of step.
            let whole = written.len() - (written.len() - HEADER_BYTE_COUNT) % RECORD_BYTE_COUNT;
            if whole != written.len() {
                OpenOptions::new().write(true).open(&records_path)?.set_len(whole as u64)?;
            }
        } else if written.is_empty() {
            records.write_all(&header(source))?;
        } else {
            return Err(io::Error::other("the light pack was made from another file of this name"));
        }
        let readers = (0..READER_COUNT).map(|_| File::open(&pieces_path)).collect::<io::Result<_>>()?;
        let at = pieces.metadata()?.len();
        Ok(Self { held: RwLock::new(held), readers, next_reader: AtomicUsize::new(0), end: Mutex::new(End { pieces, records, at }) })
    }

    /// The pieces the light pack `name` in `folder` has records of, read without opening it for
    /// anyone: another process may be adding to it.
    pub fn pieces_of(folder: &Path, name: &str, source: SourceFile) -> io::Result<HashSet<Piece>> {
        let written = std::fs::read(folder.join(format!("{name}.records")))?;
        if written.get(..HEADER_BYTE_COUNT) != Some(&header(source)) {
            return Err(io::Error::other("it was made from another file"));
        }
        Ok(written[HEADER_BYTE_COUNT..].chunks_exact(RECORD_BYTE_COUNT).map(|record| read_record(record).0).collect())
    }

    fn kept(&self, piece: Piece) -> Option<Kept> {
        self.held.read().unwrap_or_else(PoisonError::into_inner).get(&piece).copied()
    }

    pub fn holds(&self, piece: Piece) -> bool {
        self.kept(piece).is_some()
    }

    /// How the bytes kept for `piece` lie; nothing where it is not held.
    pub fn lies(&self, piece: Piece) -> Option<Lies> {
        self.kept(piece).map(|kept| kept.lies)
    }

    /// The file of the game the light pack `name` in `folder` was made from, by what its records begin with.
    pub fn source_of(folder: &Path, name: &str) -> io::Result<Option<SourceFile>> {
        let mut header = [0; HEADER_BYTE_COUNT];
        File::open(folder.join(format!("{name}.records")))?.read_exact(&mut header)?;
        let long = |place: usize| u64::from_le_bytes(header[place..place + 8].try_into().expect("eight bytes"));
        Ok((header[..8] == MARK).then(|| SourceFile { byte_count: long(8), changed_at: long(16) }))
    }

    pub fn pieces(&self) -> Vec<Piece> {
        self.held.read().unwrap_or_else(PoisonError::into_inner).keys().copied().collect()
    }

    /// Bytes on the disk.
    pub fn byte_count(&self) -> u64 {
        self.end.lock().unwrap_or_else(PoisonError::into_inner).at
    }

    /// Unpacks `piece` into `bytes`, which has its size. `room` is kept by the caller from piece to piece.
    pub fn give(&self, piece: Piece, bytes: &mut [u8], room: &mut Vec<u8>) -> Result<Lies, NotGiven> {
        let kept = self.kept(piece).filter(|_| bytes.len() == piece.byte_count as usize).ok_or(NotGiven::NotHeld)?;
        let is_packed = kept.byte_count < piece.byte_count;
        // Packed in a way this reader has no unpacker for: not held by it, and not damaged.
        if is_packed && !packers::can_unpack(kept.packer) {
            return Err(NotGiven::NotHeld);
        }
        let reader = &self.readers[self.next_reader.fetch_add(1, Ordering::Relaxed) % READER_COUNT];
        let count = kept.byte_count as usize;
        if is_packed && room.len() < count {
            room.resize(count, 0);
        }
        let on_the_disk = if is_packed { &mut room[..count] } else { &mut *bytes };
        let is_whole = read_at(reader, on_the_disk, kept.at).is_ok() && xxh3_64(on_the_disk) == kept.hash;
        if is_whole && (!is_packed || packers::unpack(kept.packer, &room[..count], bytes)) {
            return Ok(kept.lies);
        }
        self.held.write().unwrap_or_else(PoisonError::into_inner).remove(&piece);
        Err(NotGiven::Damaged)
    }

    /// Returns when everything kept is on the disk itself.
    pub fn is_on_the_disk(&self) -> io::Result<()> {
        let end = self.end.lock().unwrap_or_else(PoisonError::into_inner);
        end.pieces.sync_all()?;
        end.records.sync_all()
    }

    /// Keeps `bytes`, which `piece` unpacks to.
    pub fn keep(&self, piece: Piece, bytes: &[u8]) -> io::Result<()> {
        self.keep_packed(piece, &packed(bytes), Lies::AsInTheFile)
    }

    /// Keeps what `packed` made of the bytes of `piece`. One held already is kept anew only where
    /// it lies otherwise: the later record counts.
    pub fn keep_packed(&self, piece: Piece, packed: &Packed, lies: Lies) -> io::Result<()> {
        let mut end = self.end.lock().unwrap_or_else(PoisonError::into_inner);
        if self.kept(piece).is_some_and(|kept| kept.lies == lies) {
            return Ok(());
        }
        let Packed { bytes: packed, packer } = packed;
        let kept = Kept { at: end.at, byte_count: packed.len() as u32, hash: xxh3_64(packed), lies, packer: *packer };
        if let Err(why) = end.pieces.write_all(packed) {
            // What did arrive stays, of no use to anyone.
            end.at = end.pieces.metadata()?.len();
            return Err(why);
        }
        end.at += packed.len() as u64;
        end.records.write_all(&record(piece, kept))?;
        self.held.write().unwrap_or_else(PoisonError::into_inner).insert(piece, kept);
        Ok(())
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const SOURCE: SourceFile = SourceFile { byte_count: 1000, changed_at: 5 };

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("light-packs-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            Self(folder)
        }

        fn open(&self, source: SourceFile) -> LightPack {
            LightPack::open(&self.0, "pack", source).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn piece(offset: u64, bytes: &[u8]) -> Piece {
        Piece { offset, packed_byte_count: 7, byte_count: bytes.len() as u32, packing: 1 }
    }

    fn given(pack: &LightPack, piece: Piece) -> Result<Vec<u8>, NotGiven> {
        let mut bytes = vec![0; piece.byte_count as usize];
        pack.give(piece, &mut bytes, &mut Vec::new()).map(|_| bytes)
    }

    #[test]
    fn a_pack_holds_pieces_of_both_packers_and_a_record_from_before_the_second_is_of_the_first() {
        let folder = Folder::new("both-packers");
        let [even, _] = two_kinds();
        let (first, second) = (piece(0, &even), piece(100, &even));
        let pack = folder.open(SOURCE);
        for (piece, packer) in [(first, Packer::Lz4), (second, Packer::LzBitmap)] {
            pack.keep_packed(piece, &packers::packed_by(packer, &even), Lies::AsInTheFile).unwrap();
        }
        drop(pack);
        let pack = folder.open(SOURCE);
        assert_eq!(given(&pack, first), Ok(even.clone()));
        assert_eq!(given(&pack, second), Ok(even.clone()));
        let kept = |piece| pack.kept(piece).unwrap();
        // As every record was written before there were two packers: no bit, and read as LZ4.
        assert_eq!(record(first, kept(first))[16..20], first.packing.to_le_bytes());
        assert_eq!(read_record(&record(first, kept(first))).1.packer, Packer::Lz4);
        if cfg!(target_os = "macos") {
            assert_eq!(read_record(&record(second, kept(second))).1.packer, Packer::LzBitmap);
            assert_ne!(record(second, kept(second))[16..20], second.packing.to_le_bytes());
        }
    }

    /// Bytes that LZ4 packs, and bytes it does not.
    fn two_kinds() -> [Vec<u8>; 2] {
        let mut word = 1_u32;
        let mut noise = || {
            word = word.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (word >> 24) as u8
        };
        [(0..50_000_u32).map(|number| (number / 9) as u8).collect(), (0..5_000).map(|_| noise()).collect()]
    }

    #[test]
    fn what_is_kept_is_given_back_also_after_the_pack_was_opened_again() {
        let folder = Folder::new("kept");
        let [soft, hard] = two_kinds();
        let pack = folder.open(SOURCE);
        assert_eq!(given(&pack, piece(0, &soft)), Err(NotGiven::NotHeld));
        pack.keep(piece(0, &soft), &soft).unwrap();
        pack.keep(piece(64, &hard), &hard).unwrap();
        let byte_count = pack.byte_count();
        assert!(byte_count < 20_000, "the soft one is packed: {byte_count}");
        pack.keep(piece(0, &soft), &soft).unwrap();
        assert_eq!(pack.byte_count(), byte_count, "a piece is kept once");
        for pack in [pack, folder.open(SOURCE)] {
            assert!(given(&pack, piece(0, &soft)).as_ref() == Ok(&soft));
            assert!(given(&pack, piece(64, &hard)).as_ref() == Ok(&hard));
            assert_eq!(given(&pack, piece(64, &soft)), Err(NotGiven::NotHeld), "of another size");
        }
    }

    #[test]
    fn a_piece_in_rows_is_said_to_be_also_after_the_pack_was_opened_again() {
        let folder = Folder::new("rows");
        let [soft, hard] = two_kinds();
        let pack = folder.open(SOURCE);
        pack.keep_packed(piece(0, &soft), &packed(&soft), Lies::InRows).unwrap();
        pack.keep(piece(64, &hard), &hard).unwrap();
        for pack in [pack, folder.open(SOURCE)] {
            let lies = |piece: Piece| pack.give(piece, &mut vec![0; piece.byte_count as usize], &mut Vec::new());
            assert_eq!([lies(piece(0, &soft)), lies(piece(64, &hard))], [Ok(Lies::InRows), Ok(Lies::AsInTheFile)]);
        }
    }

    #[test]
    fn of_a_piece_kept_in_blocks_and_then_otherwise_the_later_counts() {
        let folder = Folder::new("anew");
        let [blocks, _] = two_kinds();
        let rows: Vec<u8> = blocks.iter().rev().copied().collect();
        let pack = folder.open(SOURCE);
        pack.keep(piece(0, &blocks), &blocks).unwrap();
        assert_eq!(pack.lies(piece(0, &blocks)), Some(Lies::AsInTheFile));
        pack.keep_packed(piece(0, &blocks), &packed(&rows), Lies::InTiles).unwrap();
        for pack in [pack, folder.open(SOURCE)] {
            assert!(pack.lies(piece(0, &blocks)) == Some(Lies::InTiles) && given(&pack, piece(0, &blocks)).as_ref() == Ok(&rows));
        }
    }

    #[test]
    fn the_pack_of_another_file_of_the_same_name_is_refused_and_stays() {
        let folder = Folder::new("other");
        let [soft, _] = two_kinds();
        folder.open(SOURCE).keep(piece(0, &soft), &soft).unwrap();
        assert!(LightPack::open(&folder.0, "pack", SourceFile { changed_at: 6, ..SOURCE }).is_err());
        assert!(given(&folder.open(SOURCE), piece(0, &soft)).as_ref() == Ok(&soft));
    }

    #[test]
    fn half_a_record_and_damaged_bytes_give_no_piece_and_harm_no_other() {
        let folder = Folder::new("damaged");
        let [soft, hard] = two_kinds();
        folder.open(SOURCE).keep(piece(0, &soft), &soft).unwrap();
        let records = folder.0.join("pack.records");
        OpenOptions::new().append(true).open(&records).unwrap().write_all(&[1; 13]).unwrap();
        folder.open(SOURCE).keep(piece(64, &hard), &hard).unwrap();
        let mut bytes = std::fs::read(folder.0.join("pack.pieces")).unwrap();
        bytes[20] ^= 1;
        std::fs::write(folder.0.join("pack.pieces"), bytes).unwrap();
        let pack = folder.open(SOURCE);
        assert_eq!(given(&pack, piece(0, &soft)), Err(NotGiven::Damaged));
        assert_eq!(given(&pack, piece(0, &soft)), Err(NotGiven::NotHeld));
        assert!(given(&pack, piece(64, &hard)).as_ref() == Ok(&hard));
    }
}
