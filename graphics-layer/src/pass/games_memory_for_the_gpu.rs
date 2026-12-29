//! What a run asks for the bytes of the game its commands read: where the GPU has them, known
//! when a list is recorded, since a buffer over the game's memory never moves. Who answers is
//! the book of the game's memory (`crate::memory`, through `live::memory_of_the_game`).
use super::host::BytesOfTheGame;
use graphics_layer_metal::{Address, GpuAddress};

/// Where the layer has bytes of the game for a list it records, asked by a run for every
/// buffer a command reads.
#[derive(Clone, Copy, Debug)]
pub struct AddressesByTheLayer(fn(BytesRead) -> Option<GpuAddress>);

/// What a command reads bytes of the game as. COUNT only: the addresses written and the
/// draws refused are counted by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadAs {
    Vertices,
    Indices,
    /// The record of counts a step before the pass reads.
    ARecordOfAStep,
}

/// The bytes a command reads of a buffer of the game's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BytesRead {
    pub bytes: BytesOfTheGame,
    pub read_as: ReadAs,
}

impl AddressesByTheLayer {
    pub const fn given_by(resolve: fn(BytesRead) -> Option<GpuAddress>) -> Self {
        Self(resolve)
    }

    /// The address for a command, where the layer has the bytes whole.
    pub fn address_of(&self, read: BytesRead) -> Option<Address> {
        Address::in_a_commit_buffer((self.0)(read)?)
    }
}

/// Two runs do not differ by whom they ask.
impl PartialEq for AddressesByTheLayer {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for AddressesByTheLayer {}
