//! The copies the frame book asks for around the pieces of a commit
//! (`frame_book::pictures`): each piece is committed alone, and each copy as a commit of its
//! own that is waited for, into memory made for this commit and given back at its end. Only
//! while pictures are asked for; a commit without them does not come here.
use super::metal_queue::OneQueue;
use crate::frame_book::pictures::{AroundAPiece, CopyOfATarget};
use crate::frame_book::pictures_of_the_run::{copied, stop, was_not_copied};
use crate::submission::owed::CommitNumber;
use graphics_layer_metal::list::{BoxBytes, BufferBytes, Command, ListRecorder, TextureLevel};
use graphics_layer_metal::native_library::{SharedBuffer, Work};
use std::time::{Duration, Instant};

/// How long a copy is waited for. Not measured: far more than a commit is known to take.
const MOST_WAITED_FOR_A_COPY: Duration = Duration::from_secs(5);

struct Memory {
    shared: SharedBuffer,
    /// A copy was committed and not seen to run: the GPU may write the memory at any time.
    may_still_be_written: bool,
}

fn bring(queue: &OneQueue, memory: &mut Memory, copy: &CopyOfATarget) {
    if memory.may_still_be_written {
        return was_not_copied(copy, "NOT COPIED: the copy before it was not seen to run");
    }
    let mut list = ListRecorder::new();
    list.record(Command::CopyTextureToBuffer {
        source: TextureLevel {
            texture: copy.part.texture,
            slice: copy.slice,
            mip_level: copy.part.mip_level,
        },
        source_origin: [0, 0, copy.plane],
        size: [copy.width, copy.height, copy.plane_count],
        target: BoxBytes {
            bytes: BufferBytes {
                buffer: memory.shared.handle,
                first_byte: 0,
            },
            row_byte_count: copy.row_byte_count(),
            image_byte_count: copy.byte_count_of_a_plane() as u32,
        },
    });
    // SAFETY: the texture is one the piece beside this copy names, in the same commit of the
    // submission, so it lives as long as that piece needs it; the memory is held here.
    let Ok(committed) = (unsafe { queue.library().commit(&[Work::Compute(list.finish())]) }) else {
        return was_not_copied(copy, "NOT COPIED: THE LIBRARY REFUSED THE COPY");
    };
    queue.note(committed.commit);
    if !queue.library().wait(committed.commit, MOST_WAITED_FOR_A_COPY) {
        memory.may_still_be_written = true;
        stop("STOPPED: THE GPU DID NOT RUN A COPY IN FIVE SECONDS");
        return was_not_copied(copy, "NOT COPIED: the GPU did not run the copy in five seconds");
    }
    // SAFETY: the memory has at least the bytes of the greatest copy of this commit, the
    // processor may read it until it is given back, and the one list that writes it has run.
    let bytes = unsafe { std::slice::from_raw_parts(memory.shared.bytes.as_ptr(), copy.byte_count() as usize) };
    copied(copy, bytes);
}

/// Commits `works` one by one with the copies `around` them. The number of the last commit;
/// nothing where a piece was refused, as for a commit of all at once.
pub(super) fn commit_with_copies(
    queue: &OneQueue,
    works: &[Work],
    first_piece: Option<usize>,
    around: &[AroundAPiece],
) -> Option<CommitNumber> {
    let copies = around.iter().flat_map(|around| around.in_front.iter().chain(&around.behind));
    let most_bytes = copies.map(CopyOfATarget::byte_count).max().unwrap_or(0);
    let Some(shared) = queue.library().make_shared_buffer(most_bytes) else {
        stop("STOPPED: NO MEMORY FOR A COPY");
        return queue.commit_pieces(works, first_piece, Instant::now());
    };
    let mut memory = Memory {
        shared,
        may_still_be_written: false,
    };
    let mut last = None;
    for (index, (work, around)) in works.iter().zip(around).enumerate() {
        for copy in &around.in_front {
            bring(queue, &mut memory, copy);
        }
        last = queue.commit_pieces(std::slice::from_ref(work), first_piece.map(|first| first + index), Instant::now());
        if last.is_none() {
            break;
        }
        for copy in &around.behind {
            bring(queue, &mut memory, copy);
        }
    }
    if !memory.may_still_be_written {
        // SAFETY: made here, named by the copies alone, and every one of them has run.
        unsafe { queue.library().give_back(memory.shared.handle.0) };
    }
    // The copies are commits too: what the pieces name is held until the last has run.
    last.map(|_| CommitNumber(queue.last_commit()))
}
