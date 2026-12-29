//! Where the record of the draw function a thread is in lies in the game's memory, for the
//! layer's own copy of a record of counts.
//!
//! A mesh draw from a record, of a shadow or of a pass of the layer, and a dispatch from a
//! record read a copy that a step of the layer's own list makes and bounds
//! (`crate::translation::record_bounds`), not the host's bounded copy in front of the list. Wherever the record's place in memory is not
//! known, the host's copy is read: that is so for a part of a larger buffer, and for every
//! buffer of sga while `records_after_writes` is off (that module holds the places of a
//! buffer). The host's copy leaves `PassHost` when all forms of record are the layer's.
use crate::pass::bound::{BoundBuffer, ResourceObject};
use crate::pass::host::BytesOfTheGame;
use crate::pass::render_run::RecordAsTheGameWroteIt;
use std::cell::Cell;

/// Where a draw function of the game was told its record is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordLies {
    InABufferOfSga {
        buffer: ResourceObject,
        byte_offset: u32,
    },
    /// In memory of the game that is no buffer of sga: the buffer of records it fills itself.
    AtAnAddress {
        address: u64,
        byte_count: u32,
    },
}

thread_local! {
    static RECORD_OF_THE_CALL: Cell<Option<RecordLies>> = const { Cell::new(None) };
}

/// A draw function of the game was called on this thread with a record that lies there;
/// nothing once the call is over.
pub fn the_record_of_the_call_lies(place: Option<RecordLies>) {
    RECORD_OF_THE_CALL.set(place);
}

fn as_the_game_wrote_it(
    lies: RecordLies,
    whole_buffer: impl FnOnce(ResourceObject) -> Option<BoundBuffer>,
) -> Option<RecordAsTheGameWroteIt> {
    match lies {
        RecordLies::InABufferOfSga { buffer, byte_offset } => Some(RecordAsTheGameWroteIt {
            buffer: whole_buffer(buffer)?,
            byte_offset: u64::from(byte_offset),
        }),
        RecordLies::AtAnAddress { address, byte_count } => Some(RecordAsTheGameWroteIt {
            buffer: BoundBuffer { address, byte_count },
            byte_offset: 0,
        }),
    }
}

/// Where the record of the draw function this thread is in lies, for a copy of the layer's
/// own: nothing outside a draw function with a record, and for a buffer of sga whose bytes
/// the layer does not find by address (a part of a larger buffer).
///
/// # Safety
/// The buffer that draw function named must still be alive.
pub unsafe fn record_of_the_call() -> Option<RecordAsTheGameWroteIt> {
    // SAFETY: passed on from the caller.
    as_the_game_wrote_it(RECORD_OF_THE_CALL.get()?, |buffer| unsafe {
        super::records_after_writes::whole_buffer_of_sga(buffer)
    })
}

/// Why the record of a dispatch is not copied by a step of the layer's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoBytesOfTheRecord {
    /// A buffer of sga whose bytes the layer does not find by address: a part of a larger
    /// buffer, or any buffer while `records_after_writes` is off.
    PlaceNotKnown,
    /// Not whole inside its buffer, or not at a multiple of four bytes.
    NotPlaced,
}

/// The three counts of a dispatch, twelve bytes, in a record that lies at `lies`.
///
/// # Safety
/// A buffer of sga named by `lies` must be alive.
pub unsafe fn three_counts_at(lies: RecordLies) -> Result<BytesOfTheGame, NoBytesOfTheRecord> {
    // SAFETY: passed on from the caller.
    let whole = |buffer| unsafe { super::records_after_writes::whole_buffer_of_sga(buffer) };
    three_counts_in(as_the_game_wrote_it(lies, whole).ok_or(NoBytesOfTheRecord::PlaceNotKnown)?)
}

fn three_counts_in(record: RecordAsTheGameWroteIt) -> Result<BytesOfTheGame, NoBytesOfTheRecord> {
    const BYTE_COUNT: u64 = 12;
    const ALIGNMENT_BYTE_COUNT: u64 = 4;
    let RecordAsTheGameWroteIt { buffer, byte_offset } = record;
    let inside = byte_offset
        .checked_add(BYTE_COUNT)
        .is_some_and(|end| end <= u64::from(buffer.byte_count));
    match buffer.address.checked_add(byte_offset) {
        Some(address) if inside && address.is_multiple_of(ALIGNMENT_BYTE_COUNT) => Ok(BytesOfTheGame {
            address,
            byte_count: BYTE_COUNT,
        }),
        _ => Err(NoBytesOfTheRecord::NotPlaced),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_counts_lie_whole_inside_their_buffer_at_a_multiple_of_four() {
        let at = |address, byte_count, byte_offset| {
            three_counts_in(RecordAsTheGameWroteIt {
                buffer: BoundBuffer { address, byte_count },
                byte_offset,
            })
        };
        let counts = |address| Ok(BytesOfTheGame { address, byte_count: 12 });
        assert_eq!(at(0x4000, 256, 24), counts(0x4018));
        assert_eq!(at(0x4000, 36, 24), counts(0x4018));
        assert_eq!(at(0x4000, 35, 24), Err(NoBytesOfTheRecord::NotPlaced));
        assert_eq!(at(0x4000, 256, 22), Err(NoBytesOfTheRecord::NotPlaced));
        assert_eq!(at(u64::MAX - 3, 256, 4), Err(NoBytesOfTheRecord::NotPlaced));
    }

    #[test]
    fn a_record_lies_in_its_buffer_from_the_offset_the_call_named_or_at_its_address() {
        let whole = BoundBuffer {
            address: 0x4000,
            byte_count: 256,
        };
        let in_a_buffer = RecordLies::InABufferOfSga {
            buffer: ResourceObject(0x10),
            byte_offset: 24,
        };
        assert_eq!(
            as_the_game_wrote_it(in_a_buffer, |_| Some(whole)),
            Some(RecordAsTheGameWroteIt {
                buffer: whole,
                byte_offset: 24
            })
        );
        // A buffer the layer does not find by address: the host's copy stays.
        assert_eq!(as_the_game_wrote_it(in_a_buffer, |_| None), None);
        let at = RecordLies::AtAnAddress {
            address: 0x9000,
            byte_count: 12,
        };
        assert_eq!(
            as_the_game_wrote_it(at, |_| unreachable!()),
            Some(RecordAsTheGameWroteIt {
                buffer: BoundBuffer {
                    address: 0x9000,
                    byte_count: 12
                },
                byte_offset: 0
            })
        );
    }
}
