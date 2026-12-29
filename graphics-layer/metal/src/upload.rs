//! Memory that both sides see: the Windows side writes into it, Metal reads it at a GPU address.
//! A block is handed out from its end towards its start, as the engine fills its own upload
//! blocks, in pieces aligned for the GPU.
use crate::GpuAddress;
use std::ptr::NonNull;

/// Every piece starts at a multiple of this.
pub const PIECE_ALIGNMENT_BYTE_COUNT: usize = 256;

pub struct UploadBlock {
    start: NonNull<u8>,
    gpu_address: GpuAddress,
    /// How many bytes from the start are still free.
    free_byte_count: usize,
}

/// A piece of an upload block: writable here, readable by the GPU at `gpu_address`.
pub struct UploadPiece<'block> {
    pub bytes: &'block mut [u8],
    pub gpu_address: GpuAddress,
}

impl UploadBlock {
    /// # Safety
    /// `start` must point to `byte_count` writable bytes that nothing else reads or writes
    /// while the block lives, and the GPU must see the same bytes at `gpu_address`. Both must
    /// be aligned to `PIECE_ALIGNMENT_BYTE_COUNT`.
    pub unsafe fn new(start: NonNull<u8>, gpu_address: GpuAddress, byte_count: usize) -> Self {
        Self {
            start,
            gpu_address,
            free_byte_count: byte_count,
        }
    }

    /// A zeroed piece of `byte_count` bytes, or nothing when the block has no room for it.
    pub fn take(&mut self, byte_count: usize) -> Option<UploadPiece<'_>> {
        let piece_start = self.free_byte_count.checked_sub(byte_count)? / PIECE_ALIGNMENT_BYTE_COUNT * PIECE_ALIGNMENT_BYTE_COUNT;
        self.free_byte_count = piece_start;
        // SAFETY: `new` promises the block's bytes are ours alone; this piece lies below every
        // piece handed out before and inside the block, and borrows the block while it is used.
        let bytes = unsafe { std::slice::from_raw_parts_mut(self.start.as_ptr().add(piece_start), byte_count) };
        bytes.fill(0);
        Some(UploadPiece {
            bytes,
            gpu_address: self.gpu_address.offset_by(piece_start as u64),
        })
    }

    pub fn free_byte_count(&self) -> usize {
        self.free_byte_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK_BYTE_COUNT: usize = 1024;
    const BLOCK_GPU_ADDRESS: GpuAddress = GpuAddress(0x10_0000);

    fn block(memory: &mut [u8]) -> UploadBlock {
        let start = NonNull::new(memory.as_mut_ptr()).unwrap();
        // SAFETY: the test's own memory, used through the block only. The alignment of the
        // start does not matter to a test that never shows it to a GPU.
        unsafe { UploadBlock::new(start, BLOCK_GPU_ADDRESS, memory.len()) }
    }

    #[test]
    fn pieces_come_from_the_end_aligned_and_apart() {
        let mut memory = vec![0xAAu8; BLOCK_BYTE_COUNT];
        let mut block = block(&mut memory);
        let first = block.take(100).unwrap();
        assert_eq!(first.gpu_address, BLOCK_GPU_ADDRESS.offset_by(768));
        assert_eq!(first.bytes.len(), 100);
        first.bytes.fill(1);
        let second = block.take(300).unwrap();
        assert_eq!(second.gpu_address, BLOCK_GPU_ADDRESS.offset_by(256));
        second.bytes.fill(2);
        assert_eq!(block.free_byte_count(), 256);
        assert_eq!(&memory[768..868], &[1u8; 100][..]);
        assert_eq!(&memory[256..556], &[2u8; 300][..]);
    }

    #[test]
    fn a_piece_is_zeroed() {
        let mut memory = vec![0xAAu8; BLOCK_BYTE_COUNT];
        let mut block = block(&mut memory);
        assert!(block.take(64).unwrap().bytes.iter().all(|byte| *byte == 0));
    }

    #[test]
    fn a_full_block_gives_nothing_and_keeps_what_it_has() {
        let mut memory = vec![0u8; BLOCK_BYTE_COUNT];
        let mut block = block(&mut memory);
        assert!(block.take(BLOCK_BYTE_COUNT + 1).is_none());
        assert!(block.take(BLOCK_BYTE_COUNT).is_some());
        assert!(block.take(1).is_none());
        assert_eq!(block.free_byte_count(), 0);
    }
}
