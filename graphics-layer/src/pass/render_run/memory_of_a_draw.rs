//! Where the memory of the game that a draw reads is for the GPU: its index list, its record
//! of counts, and the keeper that gives a command its address or refuses the draw.
use super::draws::{DrawRefused, GamesIndexLists, MemoryAskedFor, RecordAsTheGameWroteIt};
use crate::pass::bound::{BoundDrawState, BoundIndexBuffer};
use crate::pass::games_memory_for_the_gpu::{AddressesByTheLayer, BytesRead, ReadAs};
use crate::pass::host::BytesOfTheGame;
use crate::translation::primitives::{Indices, OwnIndexList, index_type};
use graphics_layer_metal::render_pass::IndexBuffer;
use graphics_layer_metal::{Address, GpuAddress};
/// The address of a record of counts is a multiple of this (the reader).
const RECORD_ALIGNMENT_BYTE_COUNT: u64 = 4;

/// How many bytes the record of a draw holds, by what it counts.
pub(super) const DRAW_RECORD_BYTE_COUNT: u64 = 16;
pub(super) const INDEXED_DRAW_RECORD_BYTE_COUNT: u64 = 20;
pub(super) const MESH_THREADGROUPS_RECORD_BYTE_COUNT: u64 = 12;

/// The indices a draw reads, for Metal: from `first_index` of `bound` on to its end. Metal has
/// no first index of a draw, so it is folded into where the buffer starts. `index_count` is
/// nothing when the GPU reads the counts.
pub(super) fn index_buffer_from(
    keeper: &Keeper,
    bound: BoundIndexBuffer,
    first_index: u32,
    index_count: Option<u32>,
) -> Result<IndexBuffer, DrawRefused> {
    let index_type = index_type(bound.index_byte_count).map_err(DrawRefused::IndexByteCount)?;
    let index_byte_count = index_type.index_byte_count();
    let whole_byte_count = u64::from(bound.buffer.byte_count);
    let skipped_byte_count = u64::from(first_index) * index_byte_count;
    let read_byte_count = u64::from(index_count.unwrap_or(0)) * index_byte_count;
    if skipped_byte_count + read_byte_count > whole_byte_count {
        return Err(DrawRefused::IndicesOutsideTheBuffer);
    }
    let games_address = bound.buffer.address.wrapping_add(skipped_byte_count);
    let byte_count = whole_byte_count - skipped_byte_count;
    let of_whole_indices = |number: u64| number != 0 && number.is_multiple_of(index_byte_count);
    if !of_whole_indices(games_address) || !of_whole_indices(byte_count) {
        return Err(DrawRefused::IndexBufferNotOfWholeIndices);
    }
    let address = keeper.address_of(
        BytesOfTheGame {
            address: games_address,
            byte_count,
        },
        MemoryAskedFor::IndexBuffer,
    )?;
    Ok(IndexBuffer {
        address,
        byte_count,
        index_type,
    })
}

/// Where the memory of the game a draw reads is for the GPU: the layer's own address for the
/// bytes of a buffer.
pub(super) struct Keeper {
    pub(super) addresses_by_the_layer: AddressesByTheLayer,
}

impl Keeper {
    /// The address a step of the list reads the record of a draw at: `lies` is where the
    /// caller says the game wrote it, `byte_count` how long a record of its kind is. Never
    /// handed to a draw: the draw reads the bounded copy the step makes.
    pub(super) fn address_of_a_record(&self, lies: Option<RecordAsTheGameWroteIt>, byte_count: u64) -> Result<GpuAddress, DrawRefused> {
        let RecordAsTheGameWroteIt { buffer, byte_offset } = lies.ok_or(DrawRefused::PlaceOfTheRecordNotKnown)?;
        let inside = byte_offset
            .checked_add(byte_count)
            .is_some_and(|end| end <= u64::from(buffer.byte_count));
        let placed = buffer
            .address
            .checked_add(byte_offset)
            .is_some_and(|address| address.is_multiple_of(RECORD_ALIGNMENT_BYTE_COUNT));
        if !inside || !placed {
            return Err(DrawRefused::RecordNotPlaced);
        }
        let record = BytesOfTheGame {
            address: buffer.address + byte_offset,
            byte_count,
        };
        self.address_of(record, MemoryAskedFor::Record)?
            .filled()
            .ok_or(DrawRefused::InNoMemoryTheLayerHasAnAddressFor(MemoryAskedFor::Record))
    }

    /// The address a command gets for bytes of the game it reads. They lie in a commit with a
    /// buffer of the layer's or in a mapping the layer has heard of, or the draw is refused.
    pub(super) fn address_of(&self, bytes: BytesOfTheGame, asked: MemoryAskedFor) -> Result<Address, DrawRefused> {
        let read_as = match asked {
            MemoryAskedFor::IndexBuffer => ReadAs::Indices,
            MemoryAskedFor::Record => ReadAs::ARecordOfAStep,
            _ => ReadAs::Vertices,
        };
        self.addresses_by_the_layer
            .address_of(BytesRead { bytes, read_as })
            .ok_or(DrawRefused::InNoMemoryTheLayerHasAnAddressFor(asked))
    }
}

pub(super) fn bound_indices(
    state: &BoundDrawState,
    lists: &GamesIndexLists,
    indices: Indices,
) -> Result<Option<BoundIndexBuffer>, DrawRefused> {
    match indices {
        Indices::None => Ok(None),
        Indices::Bound => state.index_buffer.map(Some).ok_or(DrawRefused::NoIndexBuffer),
        Indices::GamesOwn(list) => match list {
            OwnIndexList::Quads => lists.quads,
            OwnIndexList::Polygon => lists.polygon,
        }
        .map(Some)
        .ok_or(DrawRefused::GamesIndexListNotGiven(list)),
    }
}
