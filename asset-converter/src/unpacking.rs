//! A piece of the game's file to its bytes: what the console has hardware for.
use fast_bcpack::Tables;
use light_packs::Piece;
use std::error::Error;
use zlib_rs::{Inflate, InflateFlush, Status};

/// The two bytes before the deflated data, as every zlib stream has them.
const ZLIB_HEADER_BYTE_COUNT: usize = 2;
const WINDOW_BITS: u8 = 15;

pub struct Unpacker(Tables);

impl Unpacker {
    pub fn new(tables: &[u8]) -> Result<Self, Box<dyn Error>> {
        Ok(Self(Tables::parse(tables).map_err(|why| format!("BCPack's tables: {why}"))?))
    }

    pub fn unpacked(&self, piece: &Piece, packed: &[u8]) -> Result<Vec<u8>, Box<dyn Error + Send + Sync>> {
        let mut bytes = vec![0; piece.byte_count as usize];
        if piece.packing != 1 {
            fast_bcpack::decode((piece.packing >> 1) as u8, packed, &mut bytes, &self.0).map_err(|why| format!("BCPack: {why}"))?;
            return Ok(bytes);
        }
        let mut inflate = Inflate::new(false, WINDOW_BITS);
        let deflated = packed.get(ZLIB_HEADER_BYTE_COUNT..).ok_or("a zlib piece shorter than its header")?;
        inflate.decompress(deflated, &mut bytes, InflateFlush::Finish).map_err(|why| format!("zlib: {why:?}"))?;
        let made = inflate.total_out();
        if made == u64::from(piece.byte_count) { Ok(bytes) } else { Err(format!("zlib gave {made} of {} bytes", piece.byte_count).into()) }
    }
}

/// The zlib stream `packed` begins with: its length and the bytes it holds. Nothing where it
/// begins with none, or with one that is cut off or whose checksum is not that of its bytes.
pub fn zlib_stream(packed: &[u8]) -> Option<(usize, Vec<u8>)> {
    const FIRST_ROOM: usize = 64 << 10;
    let [method, flags, ..] = *packed else { return None };
    let is_a_header = method & 0x8f == 8 && flags & 0x20 == 0 && u16::from_be_bytes([method, flags]).is_multiple_of(31);
    if !is_a_header {
        return None;
    }
    let mut inflate = Inflate::new(true, WINDOW_BITS);
    let mut bytes = vec![0; FIRST_ROOM];
    loop {
        let (read, made) = (inflate.total_in() as usize, inflate.total_out() as usize);
        match inflate.decompress(&packed[read..], &mut bytes[made..], InflateFlush::NoFlush).ok()? {
            Status::StreamEnd => {
                bytes.truncate(inflate.total_out() as usize);
                return Some((inflate.total_in() as usize, bytes));
            }
            _ if inflate.total_out() as usize == bytes.len() => bytes.resize(bytes.len() * 2, 0),
            _ if inflate.total_in() as usize == read && inflate.total_out() as usize == made => return None,
            _ => {}
        }
    }
}
