//! A packed piece to its bytes: what the console has hardware for.
use std::cell::RefCell;
use zlib_rs::{Inflate, InflateFlush, Status};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packing {
    Not,
    /// A zlib stream.
    Deflated,
    /// BCPack over blocks of this format, BC1 to BC7.
    Blocks(u8),
}

impl Packing {
    /// The game's word for it, in the first word of a request (`request::Options`).
    pub fn word(self) -> u32 {
        match self {
            Self::Not => 0,
            Self::Deflated => 1,
            Self::Blocks(format) => u32::from(format) << 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NotUnpacked {
    #[error("the zlib stream is damaged")]
    Damaged,
    #[error("the piece has {0} bytes and not the {1} asked for")]
    OtherSize(usize, usize),
    #[error("BCPack, which only the converter of the light packs unpacks: the texture pack has none, or not all of it")]
    Blocks,
}

/// The two bytes before the deflated data, as every zlib stream has them.
const HEADER_BYTE_COUNT: usize = 2;
const WINDOW_BITS: u8 = 15;

fn inflate(packed: &[u8], bytes: &mut [u8]) -> Result<(), NotUnpacked> {
    thread_local! {
        static INFLATE: RefCell<Inflate> = RefCell::new(Inflate::new(false, WINDOW_BITS));
    }
    let deflated = packed.get(HEADER_BYTE_COUNT..).ok_or(NotUnpacked::Damaged)?;
    INFLATE.with_borrow_mut(|inflate| {
        inflate.reset(false);
        let status = inflate.decompress(deflated, bytes, InflateFlush::Finish).map_err(|_| NotUnpacked::Damaged)?;
        let made = inflate.total_out() as usize;
        // A stream that would go on past the size asked for has filled it: the console stops there too.
        let is_whole = made == bytes.len() && matches!(status, Status::StreamEnd | Status::BufError | Status::Ok);
        if is_whole { Ok(()) } else { Err(NotUnpacked::OtherSize(made, bytes.len())) }
    })
}

/// `bytes` is the whole piece unpacked.
pub fn unpack(packing: Packing, packed: &[u8], bytes: &mut [u8]) -> Result<(), NotUnpacked> {
    match packing {
        Packing::Not if packed.len() == bytes.len() => {
            bytes.copy_from_slice(packed);
            Ok(())
        }
        Packing::Not => Err(NotUnpacked::OtherSize(packed.len(), bytes.len())),
        Packing::Deflated => inflate(packed, bytes),
        Packing::Blocks(_) => Err(NotUnpacked::Blocks),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// `text` as a zlib stream.
    pub fn deflated(text: &[u8]) -> Vec<u8> {
        let mut packed = vec![0; text.len() + 64];
        let mut deflate = zlib_rs::Deflate::new(6, true, WINDOW_BITS);
        deflate.compress(text, &mut packed, zlib_rs::DeflateFlush::Finish).unwrap();
        packed.truncate(deflate.total_out() as usize);
        packed
    }

    #[test]
    fn a_zlib_piece_must_have_the_size_asked_for() {
        let text: Vec<u8> = (0..100_000_u32).map(|number| (number / 7) as u8).collect();
        let packed = deflated(&text);
        let mut bytes = vec![0; text.len()];
        assert_eq!(unpack(Packing::Deflated, &packed, &mut bytes), Ok(()));
        assert!(bytes == text);
        assert_eq!(unpack(Packing::Deflated, &packed, &mut vec![0; 100_001]), Err(NotUnpacked::OtherSize(100_000, 100_001)));
        assert_eq!(unpack(Packing::Deflated, &[0x78, 0x9c, 0xff, 0xff], &mut bytes), Err(NotUnpacked::Damaged));
    }
}
