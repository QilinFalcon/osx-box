//! Apple's LZBITMAP for the host, which is a Windows program and has no libcompression: the second packer of the
//! light packs (`packers` of the asset converter).
use super::UnpackLzBitmap;
use std::ffi::c_void;

const LZBITMAP: i32 = 0x702;

#[link(name = "compression")]
unsafe extern "C" {
    fn compression_decode_buffer(to: *mut u8, room: usize, from: *const u8, count: usize, scratch: *mut u8, algorithm: i32) -> usize;
}

/// 0 where the packed bytes gave all of the room.
///
/// # Safety
/// `words` is an `UnpackLzBitmap` whose two stretches of memory are as long as it says.
pub unsafe extern "C" fn unpack_lzbitmap(words: *mut c_void) -> i32 {
    // SAFETY: as the caller says; without scratch memory the library takes its own.
    let made = unsafe {
        let UnpackLzBitmap { packed, packed_byte_count, out, out_byte_count } = words.cast::<UnpackLzBitmap>().read();
        compression_decode_buffer(out, out_byte_count as usize, packed, packed_byte_count as usize, std::ptr::null_mut(), LZBITMAP) as u64 == out_byte_count
    };
    i32::from(!made)
}
