//! The structures that stand, by the game's address for each, and what waits to go.
//!
//! On the console a structure is bytes at an address of the game's and everything names it by
//! that address. A Metal structure is an object, so here the address is only its name. A name
//! ends when the game builds something else there or gives the memory around it back; what it
//! named goes when the GPU has run every commit that could use it.

use super::base::{Base, LayerBuffer, Moment};
use super::instances::TopLevelLayout;
use super::memory::GameRange;
use super::pool::{PoolRange, PoolRanges};
use graphics_layer_metal::list::BufferHandle;
use graphics_layer_metal::ray_structures::{GeometryTriangles, MadeStructure, StructureHandle, StructureUsage};
use std::collections::{BTreeMap, VecDeque};
use graphics_layer_metal::fast_hash::{Map as HashMap};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BottomLevel {
    pub structure: MadeStructure,
    pub structure_byte_count: u64,
    pub usage: StructureUsage,
    pub geometries: Vec<GeometryTriangles>,
    /// Its triangles in the pool, behind the dwords a program finds them by.
    pub triangles: PoolRange,
    /// Eight bytes of the pool the GPU writes the compacted size to, if the game asked for it.
    pub compacted_size: Option<PoolRange>,
    /// Another number after every build, refit and copy (`Structures::next_revision`).
    pub revision: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct TopLevel {
    pub structure: MadeStructure,
    pub usage: StructureUsage,
    pub layout: TopLevelLayout,
    pub shown: LayerBuffer,
    /// The bytes of its last build and the revisions of what they name, folded into a number.
    pub built_of: u64,
}

#[derive(Clone, Debug)]
pub enum Structure {
    Bottom(BottomLevel),
    Top(TopLevel),
}

#[derive(Debug)]
enum Gone {
    Structure(StructureHandle),
    Buffer(BufferHandle),
    /// What a top level was built from, for a later one of its size.
    BuiltFrom(LayerBuffer),
}

#[derive(Debug, Default)]
pub struct Structures {
    named: HashMap<u64, Structure>,
    /// The addresses in `named`, in order: a block given back asks for those inside it. Each
    /// with the number of its name: another one every time an address is named, not at a refit.
    names: BTreeMap<u64, u64>,
    last_name: u64,
    /// The blocks of memory the game holds structures in, by their first address.
    blocks: BTreeMap<u64, u64>,
    waiting: VecDeque<(Moment, Gone)>,
    /// Buffers top levels were built from, which nothing reads any more.
    to_build_from: Vec<LayerBuffer>,
    /// How often a top level was named or a name of one ended.
    changes_of_top_levels: u64,
    last_revision: u64,
}

impl Structures {
    pub fn at(&self, game_address: u64) -> Option<&Structure> {
        self.named.get(&game_address)
    }

    pub fn bottom_level_at(&self, game_address: u64) -> Option<&BottomLevel> {
        match self.named.get(&game_address) {
            Some(Structure::Bottom(bottom)) => Some(bottom),
            _ => None,
        }
    }

    pub fn top_level_at(&self, game_address: u64) -> Option<&TopLevel> {
        match self.named.get(&game_address) {
            Some(Structure::Top(top)) => Some(top),
            _ => None,
        }
    }

    /// For a bottom level whose triangles are about to be others, or that is a new one.
    pub fn next_revision(&mut self) -> u64 {
        self.last_revision += 1;
        self.last_revision
    }

    /// The bottom level at `game_address` stays the same structure, of other triangles.
    pub fn is_refitted(&mut self, game_address: u64) {
        let revision = self.next_revision();
        if let Some(Structure::Bottom(bottom)) = self.named.get_mut(&game_address) {
            bottom.revision = revision;
        }
    }

    /// The bottom level at `game_address` is another structure of the same triangles: the name stays the one
    /// it is. Nothing where no bottom level stands there.
    pub fn stands_in_place_of(&mut self, game_address: u64, bottom: BottomLevel) {
        if let Some(Structure::Bottom(standing)) = self.named.get_mut(&game_address) {
            *standing = bottom;
        }
    }

    /// The top level at `game_address` stays the same structure, built of something else.
    pub fn is_built_of(&mut self, game_address: u64, built_of: u64) {
        if let Some(Structure::Top(top)) = self.named.get_mut(&game_address) {
            top.built_of = built_of;
        }
    }

    pub fn changes_of_top_levels(&self) -> u64 {
        self.changes_of_top_levels
    }

    pub fn top_levels(&self) -> impl Iterator<Item = (u64, &TopLevel)> {
        self.named.iter().filter_map(|(address, structure)| match structure {
            Structure::Top(top) => Some((*address, top)),
            Structure::Bottom(_) => None,
        })
    }

    pub fn count(&self) -> usize {
        self.named.len()
    }

    /// The MiB of the bottom levels standing now: those that may be refitted, and the others.
    pub fn mib_of_bottom_levels(&self) -> (u64, u64) {
        let (mut refitted, mut others) = (0, 0);
        for structure in self.named.values() {
            if let Structure::Bottom(bottom) = structure {
                let which = if bottom.usage.bits() & StructureUsage::REFIT.bits() != 0 { &mut refitted } else { &mut others };
                *which += bottom.structure_byte_count;
            }
        }
        (refitted >> 20, others >> 20)
    }

    pub fn waiting_count(&self) -> usize {
        self.waiting.len()
    }

    /// `structure` stands at `game_address` from now on. What stood there before is not let
    /// go here: the caller says which of its parts the new one took over (`let_go_of`).
    pub fn name(&mut self, game_address: u64, structure: Structure) -> Option<Structure> {
        let is_a_top_level = matches!(structure, Structure::Top(_));
        let stood = self.named.insert(game_address, structure);
        self.last_name += 1;
        self.names.insert(game_address, self.last_name);
        self.changes_of_top_levels += u64::from(is_a_top_level || matches!(stood, Some(Structure::Top(_))));
        stood
    }

    /// The number of the name that stands at `game_address`; 0 where none does.
    pub fn number_of_the_name_at(&self, game_address: u64) -> u64 {
        self.names.get(&game_address).copied().unwrap_or(0)
    }

    pub fn forget(&mut self, game_address: u64) -> Option<Structure> {
        let stood = self.named.remove(&game_address);
        self.names.remove(&game_address);
        self.changes_of_top_levels += u64::from(matches!(stood, Some(Structure::Top(_))));
        stood
    }

    pub fn structure_goes(&mut self, structure: StructureHandle, after: Moment) {
        self.waiting.push_back((after, Gone::Structure(structure)));
    }

    pub fn buffer_goes(&mut self, buffer: BufferHandle, after: Moment) {
        self.waiting.push_back((after, Gone::Buffer(buffer)));
    }

    /// Lets every part of `structure` go after the commit `after`; the ranges of the pool
    /// through `pool`.
    pub fn let_go_of(&mut self, pool: &mut PoolRanges, structure: Structure, after: Moment) {
        match structure {
            Structure::Bottom(bottom) => {
                self.structure_goes(bottom.structure.handle, after);
                pool.give_back_after(bottom.triangles, after);
                if let Some(slot) = bottom.compacted_size {
                    pool.give_back_after(slot, after);
                }
            }
            Structure::Top(top) => {
                self.structure_goes(top.structure.handle, after);
                self.buffer_goes(top.shown.handle, after);
            }
        }
    }

    /// The game set this block aside for structures.
    pub fn block_given(&mut self, block: GameRange) {
        self.blocks.insert(block.address, block.byte_count);
    }

    /// The block the game set aside that holds `address`, if it has not given it back.
    pub fn block_holding(&self, address: u64) -> Option<GameRange> {
        let (start, byte_count) = self.blocks.range(..=address).next_back()?;
        let block = GameRange {
            address: *start,
            byte_count: *byte_count,
        };
        block.holds(address).then_some(block)
    }

    /// The game gives the block that starts at `address` back: the names inside it end.
    /// A block nobody told of ends the one name at its address.
    pub fn block_given_back(&mut self, address: u64) -> Vec<(u64, Structure)> {
        let block = GameRange {
            address,
            byte_count: self.blocks.remove(&address).unwrap_or(1),
        };
        let inside: Vec<u64> = self
            .names
            .range(block.address..)
            .map(|(name, _)| *name)
            .take_while(|name| block.holds(*name))
            .collect();
        inside
            .into_iter()
            .filter_map(|name| Some((name, self.forget(name)?)))
            .collect()
    }

    /// A buffer of `byte_count` bytes for the CPU to write a top level's build into: every top
    /// level is built every frame, and one another build of the size is done with is as good as
    /// a new one. It holds what was written last.
    pub fn buffer_to_build_from(&mut self, base: &mut (impl Base + ?Sized), byte_count: u64) -> Option<LayerBuffer> {
        match self.to_build_from.iter().position(|buffer| buffer.byte_count == byte_count) {
            Some(index) => Some(self.to_build_from.swap_remove(index)),
            None => base.make_buffer(byte_count),
        }
    }

    /// A build that reads `buffer` is recorded.
    pub fn is_built_from(&mut self, buffer: LayerBuffer, after: Moment) {
        self.waiting.push_back((after, Gone::BuiltFrom(buffer)));
    }

    /// Gives back to the base what waited for a commit the GPU has now run.
    pub fn commits_finished(&mut self, base: &mut (impl Base + ?Sized), finished: Moment) {
        while let Some((_, gone)) = self.waiting.pop_front_if(|(after, _)| *after <= finished) {
            match gone {
                Gone::Structure(structure) => base.give_back_structure(structure),
                Gone::Buffer(buffer) => base.give_back_buffer(buffer),
                Gone::BuiltFrom(buffer) => self.to_build_from.push(buffer),
            }
        }
    }
}
