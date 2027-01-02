//! How the bytes of a piece are packed in a light pack. Each record says which packer made its piece, so one
//! pack may hold pieces of both, and a pack from before the second packer reads as it always did.
//!
//! - LZ4, the first: every reader has it.
//! - LZBITMAP, of Apple's libcompression (macOS 12 and later, any Mac): about a quarter smaller on the game's
//!   archives, a seventh on its textures, and unpacked nearly as fast (M6, 2 Jan 2027: 5.6 against 6.2 GB/s a
//!   core). The converter, which runs on macOS, has it by itself; the host, which is a Windows program, is given
//!   the way to it by its macOS half (`unpack_lzbitmap_with`). A reader without it does not hold such a piece.
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packer {
    Lz4,
    LzBitmap,
}

/// Bytes as a light pack keeps them: as they are where packing makes them no smaller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packed {
    pub bytes: Vec<u8>,
    /// Of no meaning where the bytes are as they are.
    pub packer: Packer,
}

impl Packed {
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

/// Unpacks into all of the second slice, and says whether that went well.
pub type Unpack = fn(&[u8], &mut [u8]) -> bool;

static LZBITMAP_GIVEN: OnceLock<Unpack> = OnceLock::new();

/// For a reader that is not a program of macOS: its way to Apple's unpacker. The first one given stays.
pub fn unpack_lzbitmap_with(unpack: Unpack) {
    let _ = LZBITMAP_GIVEN.set(unpack);
}

#[cfg(target_os = "macos")]
mod apple {
    const LZBITMAP: i32 = 0x702;

    #[link(name = "compression")]
    unsafe extern "C" {
        fn compression_encode_buffer(to: *mut u8, room: usize, from: *const u8, count: usize, scratch: *mut u8, algorithm: i32) -> usize;
        fn compression_decode_buffer(to: *mut u8, room: usize, from: *const u8, count: usize, scratch: *mut u8, algorithm: i32) -> usize;
    }

    /// Nothing where the packed form is not smaller.
    pub fn pack(bytes: &[u8]) -> Option<Vec<u8>> {
        let mut packed = vec![0; bytes.len().saturating_sub(1)];
        // SAFETY: both slices are as long as said; without scratch memory the library takes its own.
        let count = unsafe { compression_encode_buffer(packed.as_mut_ptr(), packed.len(), bytes.as_ptr(), bytes.len(), std::ptr::null_mut(), LZBITMAP) };
        (count != 0).then(|| {
            packed.truncate(count);
            packed
        })
    }

    pub fn unpack(packed: &[u8], bytes: &mut [u8]) -> bool {
        // SAFETY: as above.
        let count = unsafe { compression_decode_buffer(bytes.as_mut_ptr(), bytes.len(), packed.as_ptr(), packed.len(), std::ptr::null_mut(), LZBITMAP) };
        count == bytes.len()
    }
}

/// Apple's unpacker where this program can reach it.
fn lzbitmap() -> Option<Unpack> {
    #[cfg(target_os = "macos")]
    return Some(apple::unpack);
    #[cfg(not(target_os = "macos"))]
    LZBITMAP_GIVEN.get().copied()
}

/// Whether a piece packed by `packer` can be unpacked here.
pub fn can_unpack(packer: Packer) -> bool {
    packer == Packer::Lz4 || lzbitmap().is_some()
}

/// Whether `packed` gave all of `bytes`.
pub fn unpack(packer: Packer, packed: &[u8], bytes: &mut [u8]) -> bool {
    match packer {
        Packer::Lz4 => lz4_flex::block::decompress_into(packed, bytes).is_ok_and(|made| made == bytes.len()),
        Packer::LzBitmap => lzbitmap().is_some_and(|unpack| unpack(packed, bytes)),
    }
}

fn lz4(bytes: &[u8]) -> Packed {
    let packed = lz4_flex::block::compress(bytes);
    Packed { bytes: if packed.len() < bytes.len() { packed } else { bytes.to_vec() }, packer: Packer::Lz4 }
}

/// `bytes` by the packer that is asked for: LZ4, or LZBITMAP on macOS where `LIGHT_PACKS_PACKER=lzbitmap` says
/// so. The second is not the one that is made until the game was driven with it.
pub fn packed(bytes: &[u8]) -> Packed {
    packed_by(wanted(), bytes)
}

pub fn packed_by(packer: Packer, bytes: &[u8]) -> Packed {
    #[cfg(target_os = "macos")]
    if packer == Packer::LzBitmap {
        return match apple::pack(bytes) {
            Some(packed) => Packed { bytes: packed, packer },
            None => Packed { bytes: bytes.to_vec(), packer },
        };
    }
    let _ = packer;
    lz4(bytes)
}

fn wanted() -> Packer {
    static WANTED: OnceLock<Packer> = OnceLock::new();
    *WANTED.get_or_init(|| {
        let is_the_second = std::env::var("LIGHT_PACKS_PACKER").is_ok_and(|named| named.eq_ignore_ascii_case("lzbitmap"));
        if cfg!(target_os = "macos") && is_the_second { Packer::LzBitmap } else { Packer::Lz4 }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn even() -> Vec<u8> {
        (0..200_000_u32).map(|number| (number / 9) as u8).collect()
    }

    #[test]
    fn both_packers_give_the_bytes_back() {
        for packer in [Packer::Lz4, Packer::LzBitmap] {
            let packed = packed_by(packer, &even());
            assert!(packed.len() < even().len(), "{packer:?}");
            let mut back = vec![0; even().len()];
            assert!(unpack(packed.packer, &packed.bytes, &mut back), "{packer:?}");
            assert_eq!(back, even(), "{packer:?}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_second_packer_is_apples_and_is_not_read_as_the_first() {
        let packed = packed_by(Packer::LzBitmap, &even());
        assert_eq!(packed.packer, Packer::LzBitmap);
        assert!(!unpack(Packer::Lz4, &packed.bytes, &mut vec![0; even().len()]));
        assert!(can_unpack(Packer::LzBitmap));
    }

    #[test]
    fn what_no_packer_makes_smaller_is_kept_as_it_is() {
        let mut word = 1_u32;
        let noise: Vec<u8> = (0..5_000)
            .map(|_| {
                word = word.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (word >> 24) as u8
            })
            .collect();
        for packer in [Packer::Lz4, Packer::LzBitmap] {
            assert_eq!(packed_by(packer, &noise).bytes, noise, "{packer:?}");
        }
    }
}
