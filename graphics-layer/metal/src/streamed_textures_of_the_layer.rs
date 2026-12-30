//! The streamed textures of the layer: what the game's three calls say of a texture goes in,
//! and what comes out is asked of whoever has the device (`StreamedTextureMaker`) and the
//! queue (`ListsOfTheLayer`): a texture made once, tiles of a heap for the levels that arrive
//! in one change a texture, their rows put into staging and copied by a list of the layer's,
//! tiles and texture let go after the last list that writes them has run.
//!
//! Three parts decide, each in its own file: `streamed_texture_book` (which levels a texture
//! holds and when they may go), `tile_heaps` (which tiles are whose) and `streamed_texture`
//! (the tail). This file joins them in two halves that are kept apart on purpose:
//! - `StreamedTexturesSaid`: what the game says (`view_written_from`,
//!   `view_written_as_nothing`, `given_back`) changes the book and makes nothing. It is small
//!   enough for the game's own call, and it is all that call has to wait for.
//! - `StreamedTexturesMade`: the bringing (`bring` into a `Round`, `commit`, `let_go`) asks
//!   the device and may run later and on another thread. What it learns that the book has to
//!   know (a list written, what may go) passes between the two in values.
//!
//! **What a program is to find for a texture** (`show`, `entry_of`): the entry of a view from
//! the first level the game wrote, one view a first level, made once and kept until the
//! texture goes. The entry holds from the moment the list that brought the view's finest
//! level has run, never before: whoever writes it into a heap writes with the CPU, and a list
//! already on the queue reads what is written at once. Until then the entry before stands.
//! Levels that leave and a texture that goes are the other way round: the entry stops showing
//! them first (`HearsTheEntries` is told inside the call), their tiles are taken after, and
//! the taking is work of the queue, behind every list committed until then.
//!
//! Where the device or the host refuses something the levels are not brought and the refusal
//! is counted in capitals; the book is not turned back. While nothing reads these textures
//! that is a wrong count and no wrong picture. Before anything reads them it has to become a
//! texture that stays the host's.
use crate::heap::HeapEntry;
use crate::kept_for_reuse::KeptForReuse;
use crate::list::{Barrier, BarrierScope, BoxBytes, BufferBytes, BufferHandle, Command, ListRecorder, RecordedList, Size, TextureLevel};
use crate::render_pass::TextureHandle;
use crate::stages::{Stages, Visibility};
use crate::textures_over_pages::PagesOfATexture;
use crate::streamed_texture::{StreamedTextureDescription, levels_given_tiles, levels_losing_tiles};
use crate::streamed_texture_book::{AfterAViewWritten, ListNumber, MayGo, StreamedTextureBook, WholeTexture};
use crate::tile_heaps::{HeapAfterAGivingBack, TileHeapNumber, TileHeaps, TileRun};
use std::collections::BTreeMap;
use crate::fast_hash::{Map as HashMap};
use std::ops::Range;
use std::ptr::NonNull;

/// A heap of tiles, by the name its maker has for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HeapHandle(pub u64);

/// A texture as the device made it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeTexture {
    pub handle: TextureHandle,
    /// The levels from this one on share the tail; the count of levels where there is none.
    pub first_level_in_the_tail: u32,
    /// The tiles each level takes, all its layers together: of the tail's first level the
    /// tail's, none for a level inside the tail, none at all for a plain texture.
    pub tile_counts: Vec<u32>,
}

/// A view of a texture of the layer's from a level to the last, as the device made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MadeView {
    /// The view as a thing to let go, like a texture.
    pub handle: TextureHandle,
    /// What an entry names it by.
    pub resource_id: u64,
}

/// Memory the layer fills with rows and a list reads as a buffer.
#[derive(Clone, Copy, Debug)]
pub struct Staging {
    pub buffer: BufferHandle,
    /// Writable for the bytes asked, until the staging is let go.
    pub bytes: NonNull<u8>,
}

/// A level and the first of the tiles of a heap it gets: one layer's after the other's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TilesOfALevel {
    pub level: u32,
    pub first_tile: u32,
}

/// Whoever has the device. The native half of every answer is the layer's own
/// (`native/metal4_streamed_textures.m`, `metal4_tile_heaps.m`, the copies of a list); the
/// maker runs it and knows the things made by handles.
pub trait StreamedTextureMaker: std::fmt::Debug {
    /// What the device says of tiles at the layer's page size: whether it gives pages of a
    /// heap to a texture at all, and the bytes of a tile
    /// (`crate::streamed_texture::what_the_device_lacks` judges it). Nothing while there is
    /// no device yet: that is not a device that cannot.
    fn tile_measures(&self) -> Option<(bool, u64)>;
    /// What the device holds and what the system recommends it hold; nothing where the device
    /// cannot be asked.
    fn memory_of_the_device(&self) -> Option<DeviceMemory>;
    /// Sparse or plain by its size, at the layer's page size.
    fn texture(&self, description: StreamedTextureDescription) -> Option<MadeTexture>;
    /// Sparse whatever its size: its tiles will be pages that hold its bytes already.
    fn texture_over_pages(&self, description: StreamedTextureDescription) -> Option<MadeTexture>;
    /// The tiles of textures made over pages are these from now on, for every list committed
    /// later. Whether they are, for each.
    fn map_pages(&self, textures: &[PagesOfATexture]) -> Vec<bool>;
    fn let_a_texture_go(&self, texture: TextureHandle);
    /// A view made by `view_from`; it goes before its texture.
    fn let_a_view_go(&self, view: TextureHandle);
    /// A view of `texture` that shows the levels from `first_level` on, so that a program
    /// sees the size of that level as the texture's.
    fn view_from(&self, texture: TextureHandle, first_level: u32) -> Option<MadeView>;
    fn heap(&self, tile_count: u32) -> Option<HeapHandle>;
    fn let_a_heap_go(&self, heap: HeapHandle);
    /// One change of the pages of a texture, in the queue's order: `gives` get tiles of
    /// `heap`, `taken_levels` lose theirs.
    fn change_the_tiles(&self, texture: TextureHandle, heap: Option<HeapHandle>, gives: &[TilesOfALevel], taken_levels: &[u32]);
    fn staging(&self, byte_count: usize) -> Option<Staging>;
    fn let_a_staging_go(&self, staging: BufferHandle);
}

/// The memory of the device, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceMemory {
    pub allocated: u64,
    /// The working set the system recommends for the device. Past it the system refuses
    /// nothing and the GPU's work begins to fail.
    pub recommended_working_set: u64,
}

impl DeviceMemory {
    /// Whether `byte_count` more can be allocated and an eighth of the recommended working
    /// set still stays free: for the targets the game makes when it changes its frame, and
    /// for whoever else allocates between this question and the allocation. The eighth is a
    /// choice.
    pub fn has_room_for(&self, byte_count: u64) -> bool {
        let kept_free = self.recommended_working_set / 8;
        self.allocated.saturating_add(byte_count).saturating_add(kept_free) <= self.recommended_working_set
    }
}

/// The place of the layer's own lists in the order of submission.
pub trait ListsOfTheLayer {
    /// Submits a list behind everything submitted before; its number in the order of
    /// submission, or nothing where it was not taken.
    fn commit(&self, list: &RecordedList) -> Option<ListNumber>;
    /// Every list up to this number has run.
    fn finished_up_to(&self) -> ListNumber;
    /// A list with a greater number, the game's too, is handed to the GPU after this was asked:
    /// it finds in the heap whatever was written there before.
    fn handed_in_up_to(&self) -> ListNumber;
}

/// Who is told what a program is to find for a texture of the layer, each time it changes.
/// Told on the bringing thread and inside the call that changed it: when the call returns,
/// whoever holds entries has the new one everywhere, and what the entry before showed may go.
pub trait HearsTheEntries {
    /// Nothing: the view shows nothing, or the texture is given back.
    fn the_entry_of_a_texture_is_now(&self, texture: u64, entry: Option<HeapEntry>);
}

/// The rows of one level of one layer in staging: `row_count` rows of `row_byte_count` bytes
/// with nothing between, for a box of `size` texels; of a volume as many times as the level
/// has slices, slice after slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowsOfALevel {
    pub level: u32,
    pub layer: u32,
    pub size: [u32; 2],
    pub row_byte_count: u32,
    pub row_count: u32,
    /// 1 but for a volume.
    pub slice_count: u32,
}

impl RowsOfALevel {
    fn slice_byte_count(&self) -> usize {
        self.row_byte_count as usize * self.row_count as usize
    }

    pub fn byte_count(&self) -> usize {
        self.slice_byte_count() * self.slice_count as usize
    }
}

/// A box of one level of one layer whose rows lie in a buffer already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxOfALevel {
    pub level: u32,
    pub layer: u32,
    /// In texels.
    pub origin: Size,
    pub size: Size,
    pub rows: BoxBytes,
}

/// The staging of one bringing, for whoever fills it. It stands until the round it was handed
/// out for has run, or was not taken by the queue.
#[derive(Debug)]
pub struct RowsToFill {
    bytes: NonNull<u8>,
    rows: Vec<RowsOfALevel>,
}

// SAFETY: the bytes are named by this value alone until the round's list reads them.
unsafe impl Send for RowsToFill {}

impl RowsToFill {
    /// `fill` writes the rows of each level, one after the other. Before the round is
    /// committed: its list reads what is written here.
    pub fn fill(self, mut fill: impl FnMut(&RowsOfALevel, &mut [u8])) {
        let mut first_byte = 0;
        for level in &self.rows {
            let byte_count = level.byte_count();
            // SAFETY: the maker gave writable bytes for all the rows, which are this value's
            // alone; each level has its own.
            fill(level, unsafe {
                std::slice::from_raw_parts_mut(self.bytes.as_ptr().add(first_byte), byte_count)
            });
            first_byte += byte_count;
        }
    }
}

/// Levels of a texture of the layer that are to get tiles and bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToBring {
    /// The layer's own number of the texture: a texture of the game's that comes again at
    /// the address of one given back is another.
    pub texture: u64,
    pub levels: Range<u32>,
}

/// The work of one bringing, for one list.
#[derive(Default)]
pub struct Round {
    list: ListRecorder,
    /// Each with its bytes.
    stagings: Vec<(Staging, usize)>,
    textures_written: Vec<u64>,
    /// What each texture's view shows once this round's list has run; nothing for "nothing".
    shown: Vec<(u64, Option<Shown>)>,
}

/// What a program is to find for a texture: the entry of the view from `first_level`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    first_level: u32,
    entry: HeapEntry,
}

impl Shown {
    /// The view begins at its first level, and all its levels have their bytes before the
    /// entry holds: no least level is said.
    fn from(first_level: u32, view: &MadeView) -> Self {
        Self {
            first_level,
            entry: HeapEntry {
                address: 0,
                texture_id: view.resource_id,
                metadata: 0,
            },
        }
    }
}

#[derive(Clone, Copy)]
enum Going {
    /// With its bytes.
    Staging(Staging, usize),
    Heap(HeapHandle),
    Texture(TextureHandle),
    View(TextureHandle),
}

struct Made {
    description: StreamedTextureDescription,
    texture: MadeTexture,
    /// The tiles each level has now.
    tiles: BTreeMap<u32, TileRun>,
    /// The views made, by their first level.
    views: BTreeMap<u32, MadeView>,
    /// What a program is to find for the texture now; nothing for "nothing".
    shown: Option<Shown>,
}

impl Made {
    /// The bytes of its tiles where it is small and all its levels are there, so that one just
    /// like it can be this one. Of a plain texture, which has none, a tile's: the device makes
    /// only what fits one so.
    fn byte_count_to_keep(&self, tile_byte_count: u64) -> Option<u64> {
        const MOST_TILES: u32 = 8;
        let levels = self.texture.tile_counts.iter().zip(0..).filter(|(tiles, _)| **tiles != 0);
        let is_whole = levels.clone().all(|(_, level)| self.tiles.contains_key(&level));
        let tile_count: u32 = levels.map(|(tiles, _)| tiles).sum();
        (is_whole && tile_count <= MOST_TILES).then(|| u64::from(tile_count.max(1)) * tile_byte_count)
    }
}

/// A list of the layer's that was submitted, and the textures it writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub list: ListNumber,
    pub textures: Vec<u64>,
}

/// What the game said of its streamed textures, and what follows for the layer's.
pub struct StreamedTexturesSaid {
    book: StreamedTextureBook,
    /// The layer's number of each texture of the game's that is not given back.
    numbers: HashMap<u64, u64>,
    newest_number: u64,
    /// The newest list of the layer's: the last that can have written a texture when the
    /// game says something of it. The lists of others that read these textures are waited
    /// for by whoever drives this, before what the book lets go is let go.
    newest_list: ListNumber,
}

impl StreamedTexturesSaid {
    pub fn new() -> Self {
        Self {
            book: StreamedTextureBook::new(),
            numbers: HashMap::default(),
            newest_number: 0,
            newest_list: ListNumber(0),
        }
    }

    /// The game wrote the view of its texture `games_texture` from `first_level`. `whole` is
    /// asked if the texture is to be made. What is to be brought, if anything.
    pub fn view_written_from(&mut self, games_texture: u64, first_level: u32, whole: impl FnOnce() -> WholeTexture) -> Option<ToBring> {
        let texture = self.number_without_a_life(games_texture);
        match self.book.view_written_from(texture, first_level, whole, self.newest_list) {
            AfterAViewWritten::Bring { levels } => Some(ToBring { texture, levels }),
            AfterAViewWritten::NothingToBring => None,
        }
    }

    /// The layer's number of the game's texture, given now where it has none. The book does not
    /// hear of it: for a texture whose levels nobody brings (`textures_over_pages`).
    pub fn number_without_a_life(&mut self, games_texture: u64) -> u64 {
        *self.numbers.entry(games_texture).or_insert_with(|| {
            self.newest_number += 1;
            self.newest_number
        })
    }

    /// Whether a texture of the layer's stands for this one of the game's.
    pub fn has(&self, games_texture: u64) -> bool {
        self.numbers.contains_key(&games_texture)
    }

    /// The layer's number of the texture that stands for this one of the game's.
    pub fn number_of(&self, games_texture: u64) -> Option<u64> {
        self.numbers.get(&games_texture).copied()
    }

    /// The bytes of the game's texture changed in its memory while its view stayed: the
    /// levels the layer's texture holds are to be brought again, into the tiles they have,
    /// and the view shows what it showed. Nothing for a texture the layer has none for, or
    /// whose view shows nothing.
    pub fn bytes_changed(&self, games_texture: u64) -> Option<(ToBring, u32)> {
        let texture = *self.numbers.get(&games_texture)?;
        let shown_from = self.book.first_level_shown(texture)?;
        let levels = self.book.levels_held(texture)?;
        let to_bring = ToBring { texture, levels };
        Some((to_bring, shown_from))
    }

    /// The game wrote the record for "nothing" into the view of its texture.
    pub fn view_written_as_nothing(&mut self, games_texture: u64) {
        if let Some(texture) = self.numbers.get(&games_texture) {
            self.book.view_written_as_nothing(*texture, self.newest_list);
        }
    }

    /// The game gave its texture back. The layer's ends after the last list that writes it.
    pub fn given_back(&mut self, games_texture: u64) {
        if let Some(texture) = self.numbers.remove(&games_texture) {
            self.book.given_back(texture, self.newest_list);
        }
    }

    /// What of `to_bring` is still to be brought: levels the view has left since, and whose
    /// tiles the book has let go, are not.
    pub fn still_to_bring(&self, to_bring: &ToBring) -> Option<Range<u32>> {
        let held = self.book.levels_held(to_bring.texture)?;
        let levels = to_bring.levels.start.max(held.start)..to_bring.levels.end;
        (!levels.is_empty()).then_some(levels)
    }

    /// Levels of `to_bring` could not be brought (`StreamedTexturesMade::bring`).
    pub fn not_brought(&mut self, to_bring: &ToBring, levels: &Range<u32>) {
        self.book.not_brought(to_bring.texture, levels);
    }

    /// A list of the layer's was submitted: nothing it writes goes before it has run.
    pub fn written(&mut self, written: &Written) {
        self.newest_list = written.list;
        for texture in &written.textures {
            self.book.written_by(*texture, written.list);
        }
    }

    /// Every list up to `finished` has run: what may go now. Each answer is given once.
    pub fn lists_have_run(&mut self, finished: ListNumber) -> Vec<MayGo> {
        self.book.lists_have_run(finished)
    }

    pub fn counts(&self) -> Vec<(&'static str, u64)> {
        self.book.counts()
    }
}

/// Past these what was kept longest goes.
const MOST_BYTES_OF_SPARE_TEXTURES: u64 = 16 << 20;
const MOST_BYTES_OF_SPARE_STAGINGS: u64 = 32 << 20;

/// Up to this many bytes a staging is made in one of few sizes and kept, so that one fits the
/// next texture too. A larger one is as large as asked and goes: rounded up and kept, a few of
/// them would hold memory the game needs.
const MOST_BYTES_OF_A_STAGING_KEPT: usize = 1 << 20;

fn staging_byte_count(byte_count: usize) -> usize {
    match byte_count <= MOST_BYTES_OF_A_STAGING_KEPT {
        true => byte_count.next_power_of_two().max(16 << 10),
        false => byte_count,
    }
}

/// What the device made for the streamed textures of the layer.
pub struct StreamedTexturesMade {
    heaps: TileHeaps,
    heap_byte_count: u64,
    heap_handles: HashMap<TileHeapNumber, HeapHandle>,
    made: HashMap<u64, Made>,
    /// Small textures the game gave back, whole and with their views, for the next alike.
    spare_textures: KeptForReuse<StreamedTextureDescription, Made>,
    /// By their bytes.
    spare_stagings: KeptForReuse<usize, Staging>,
    /// What goes when a list has run: a staging that list reads, or a heap or a texture
    /// whose last change of tiles the queue was given before that list.
    going_after: Vec<(ListNumber, Going)>,
    /// What the views of each committed round show once its list has run (nothing: the round
    /// had no list), in the order of the rounds: none holds before the one in front of it.
    shown_after: std::collections::VecDeque<(Option<ListNumber>, Vec<(u64, Option<Shown>)>)>,
    counts: BTreeMap<&'static str, u64>,
}

impl StreamedTexturesMade {
    /// `tiles_in_a_heap`, `heap_byte_count`: the size of every heap.
    pub fn new(tiles_in_a_heap: u32, heap_byte_count: u64) -> Self {
        Self {
            heaps: TileHeaps::new(tiles_in_a_heap),
            heap_byte_count,
            heap_handles: HashMap::default(),
            made: HashMap::default(),
            spare_textures: KeptForReuse::new(MOST_BYTES_OF_SPARE_TEXTURES),
            spare_stagings: KeptForReuse::new(MOST_BYTES_OF_SPARE_STAGINGS),
            going_after: Vec::new(),
            shown_after: std::collections::VecDeque::new(),
            counts: BTreeMap::new(),
        }
    }

    fn count(&mut self, what: &'static str, how_many: u64) {
        *self.counts.entry(what).or_default() += how_many;
    }

    fn staging(&mut self, maker: &dyn StreamedTextureMaker, byte_count: usize) -> Option<(Staging, usize)> {
        let byte_count = staging_byte_count(byte_count);
        let staging = self.spare_stagings.take(&byte_count).or_else(|| maker.staging(byte_count))?;
        Some((staging, byte_count))
    }

    /// No list reads `staging` any more.
    fn a_staging_is_free(&mut self, maker: &dyn StreamedTextureMaker, (staging, byte_count): (Staging, usize)) {
        if byte_count > MOST_BYTES_OF_A_STAGING_KEPT {
            return maker.let_a_staging_go(staging.buffer);
        }
        for gone in self.spare_stagings.keep(byte_count, byte_count as u64, staging) {
            maker.let_a_staging_go(gone.buffer);
        }
    }

    /// Brings levels into `round`: the texture is made if the device has none for it yet, the levels get tiles in
    /// one change, and the round's list copies the rows of each level out of staging. `rows` are
    /// the levels brought, one after the other, each with its layers. Their staging is handed
    /// out to be filled, on any thread, before the round is committed.
    ///
    /// Whether they were brought. Where not, nothing of the texture has changed: no tiles
    /// given, nothing in the round. A new heap is asked for only while the device has room
    /// for it (`DeviceMemory::has_room_for`): no allocation is tried that could fail.
    #[must_use]
    pub fn bring(
        &mut self,
        maker: &dyn StreamedTextureMaker,
        round: &mut Round,
        to_bring: &ToBring,
        description: StreamedTextureDescription,
        rows: &[RowsOfALevel],
        hand_out: impl FnOnce(RowsToFill),
    ) -> bool {
        if !self.is_made(maker, to_bring.texture, description) {
            return false;
        }
        if rows.is_empty() {
            return true;
        }
        let byte_count: usize = rows.iter().map(RowsOfALevel::byte_count).sum();
        let Some((staging, staging_byte_count)) = self.staging(maker, byte_count) else {
            self.count("NOT BROUGHT: THE DEVICE GAVE NO STAGING", 1);
            return false;
        };
        let mut first_byte = 0;
        let boxes: Vec<BoxOfALevel> = rows
            .iter()
            .map(|level| {
                let bytes = BufferBytes {
                    buffer: staging.buffer,
                    first_byte,
                };
                first_byte += level.byte_count() as u64;
                BoxOfALevel {
                    level: level.level,
                    layer: level.layer,
                    origin: [0, 0, 0],
                    size: [level.size[0], level.size[1], level.slice_count],
                    rows: BoxBytes {
                        bytes,
                        row_byte_count: level.row_byte_count,
                        image_byte_count: level.slice_byte_count() as u32,
                    },
                }
            })
            .collect();
        if !self.bring_boxes(maker, round, to_bring, description, &boxes) {
            self.a_staging_is_free(maker, (staging, staging_byte_count));
            return false;
        }
        hand_out(RowsToFill {
            bytes: staging.bytes,
            rows: rows.to_vec(),
        });
        round.stagings.push((staging, staging_byte_count));
        self.count("bytes brought", byte_count as u64);
        true
    }

    /// Whether there is a texture of the device for `texture`. Made with the first levels that
    /// come, whichever note of the texture brings them: an earlier one may have been left
    /// before it was brought.
    fn is_made(&mut self, maker: &dyn StreamedTextureMaker, texture: u64, description: StreamedTextureDescription) -> bool {
        if !self.made.contains_key(&texture) {
            if let Some(spare) = self.spare_textures.take(&description) {
                self.made.insert(texture, spare);
                self.count("textures that were one given back before", 1);
            } else if let Some(made) = maker.texture(description) {
                let made = Made {
                    description,
                    texture: made,
                    tiles: BTreeMap::new(),
                    views: BTreeMap::new(),
                    shown: None,
                };
                self.made.insert(texture, made);
            } else {
                self.count("NOT MADE BY THE DEVICE: a texture", 1);
            }
        }
        self.made.contains_key(&texture)
    }

    /// As `bring`, of levels whose rows lie in buffers already: `boxes` make up the levels
    /// brought, one level after the other. The caller keeps those bytes as they are until the
    /// round's list has run.
    #[must_use]
    pub fn bring_boxes(
        &mut self,
        maker: &dyn StreamedTextureMaker,
        round: &mut Round,
        to_bring: &ToBring,
        description: StreamedTextureDescription,
        boxes: &[BoxOfALevel],
    ) -> bool {
        if !self.is_made(maker, to_bring.texture, description) {
            return false;
        }
        let (Some(first), Some(last)) = (boxes.first(), boxes.last()) else {
            return true;
        };
        let made = self.made.get_mut(&to_bring.texture).expect("looked at above");
        let handle = made.texture.handle;
        let tail = made.texture.first_level_in_the_tail;
        let levels = first.level..last.level + 1;
        let given: Vec<(u32, u32)> = levels_given_tiles(&levels, tail, made.tiles.contains_key(&tail))
            .into_iter()
            .filter_map(|level| Some((level, *made.texture.tile_counts.get(level as usize)?)))
            .filter(|(_, tile_count)| *tile_count != 0)
            // Tiles a level kept from a bringing whose rows could not be read are its tiles.
            .filter(|(level, _)| !made.tiles.contains_key(level))
            .collect();
        let tile_count: u32 = given.iter().map(|(_, tile_count)| tile_count).sum();
        if tile_count != 0 {
            let Ok(taken) = self.heaps.take(tile_count) else {
                self.count("NOT BROUGHT: more tiles at once than a heap holds", 1);
                return false;
            };
            if taken.begins_a_heap {
                let heap = match maker
                    .memory_of_the_device()
                    .is_some_and(|memory| memory.has_room_for(self.heap_byte_count))
                {
                    true => maker
                        .heap(self.heaps.tiles_in_a_heap())
                        .ok_or("NOT BROUGHT: THE DEVICE MADE NO HEAP"),
                    false => Err("not brought: the device has no room for another heap"),
                };
                match heap {
                    Ok(heap) => self.heap_handles.insert(taken.run.heap, heap),
                    Err(why) => {
                        self.heaps.the_heap_could_not_be_made(taken.run);
                        self.count(why, 1);
                        return false;
                    }
                };
            }
            let mut first_tile = taken.run.first_tile;
            let mut gives = Vec::with_capacity(given.len());
            for (level, tile_count) in given {
                gives.push(TilesOfALevel { level, first_tile });
                let run = TileRun {
                    heap: taken.run.heap,
                    first_tile,
                    tile_count,
                };
                made.tiles.insert(level, run);
                first_tile += tile_count;
            }
            maker.change_the_tiles(handle, self.heap_handles.get(&taken.run.heap).copied(), &gives, &[]);
            self.count("changes of tiles, one a texture: levels given tiles", 1);
        }
        if round.list.is_empty() {
            round.list.record(Command::Barrier(Barrier {
                scope: BarrierScope::QueueToEncoder,
                after_stages: Stages::RESOURCE_STATE,
                before_stages: Stages::BLIT,
                visibility: Visibility::Device,
            }));
        }
        for of in boxes {
            round.list.record(Command::CopyBufferToTexture {
                source: of.rows,
                size: of.size,
                target: TextureLevel {
                    texture: handle,
                    slice: of.layer,
                    mip_level: of.level,
                },
                target_origin: of.origin,
            });
        }
        round.textures_written.push(to_bring.texture);
        self.count("levels brought", u64::from(levels.end - levels.start));
        true
    }

    /// The list the entries in front wait for, if any do: whoever drives this waits for it.
    pub fn list_the_entries_wait_for(&self) -> Option<ListNumber> {
        self.shown_after.front()?.0
    }

    /// The game's view of the layer's texture `texture` shows the levels from `first_level`
    /// on, or nothing: its entry is that once the list of `round` has run. The view is made where
    /// the texture has none from that level. For a view that brings levels this comes after
    /// their `bring` into the same round.
    pub fn show(&mut self, maker: &dyn StreamedTextureMaker, round: &mut Round, texture: u64, first_level: Option<u32>) {
        let Some(made) = self.made.get_mut(&texture) else {
            // No levels of it ever came: its note was left before it was brought.
            return self.count("nothing to show: a view of a texture no levels were brought of", 1);
        };
        let Some(first_level) = first_level else {
            return round.shown.push((texture, None));
        };
        let (view, made_now) = match made.views.get(&first_level) {
            Some(view) => (Some(*view), false),
            None => (maker.view_from(made.texture.handle, first_level), true),
        };
        let Some(view) = view else {
            return self.count("NOT SHOWN: THE DEVICE MADE NO VIEW", 1);
        };
        made.views.insert(first_level, view);
        round.shown.push((texture, Some(Shown::from(first_level, &view))));
        self.count("views made, one a first level of a texture", u64::from(made_now));
    }

    /// What a program is to find for the layer's texture `texture` now. Nothing for a view
    /// that shows nothing, and for a texture the layer has not.
    pub fn entry_of(&self, texture: u64) -> Option<HeapEntry> {
        Some(self.made.get(&texture)?.shown?.entry)
    }

    /// The layer's texture `texture` as the device made it; nothing before it is made.
    pub fn handle_of(&self, texture: u64) -> Option<TextureHandle> {
        Some(self.made.get(&texture)?.texture.handle)
    }

    /// Submits the list of `round`, if it holds anything; the entries of the round hold when
    /// it has run (`let_go`). What comes back is for the book: nothing the list writes goes
    /// before it has run.
    pub fn commit(&mut self, queue: &dyn ListsOfTheLayer, maker: &dyn StreamedTextureMaker, round: Round) -> Option<Written> {
        let written = match round.textures_written.is_empty() {
            true => None,
            false => {
                let Some(list) = queue.commit(&round.list.finish()) else {
                    for staging in round.stagings {
                        self.a_staging_is_free(maker, staging);
                    }
                    self.count("NOT BROUGHT: A LIST NOT TAKEN BY THE HOST", 1);
                    self.count(
                        "NOT SHOWN: views of a round whose list the host did not take",
                        round.shown.len() as u64,
                    );
                    return None;
                };
                self.going_after.extend(
                    round
                        .stagings
                        .into_iter()
                        .map(|(staging, byte_count)| (list, Going::Staging(staging, byte_count))),
                );
                self.count("lists committed", 1);
                Some(Written {
                    list,
                    textures: round.textures_written,
                })
            }
        };
        self.shown_after
            .push_back((written.as_ref().map(|written| written.list), round.shown));
        written
    }

    /// The entries of the rounds whose lists have run hold from now.
    fn show_what_has_run(&mut self, finished: ListNumber, hears: &dyn HearsTheEntries) {
        while self
            .shown_after
            .front()
            .is_some_and(|(list, _)| list.is_none_or(|list| list <= finished))
        {
            let (_, shown) = self.shown_after.pop_front().expect("looked at above");
            for (texture, shown) in shown {
                self.the_texture_shows(texture, shown, hears);
                self.count("entries of views changed when their list had run", 1);
            }
        }
    }

    fn the_texture_shows(&mut self, texture: u64, shown: Option<Shown>, hears: &dyn HearsTheEntries) {
        if let Some(made) = self.made.get_mut(&texture) {
            made.shown = shown;
            hears.the_entry_of_a_texture_is_now(texture, shown.map(|shown| shown.entry));
        }
    }

    /// Before the levels up to `end` of `texture` lose their tiles (all of them: the texture
    /// goes), no entry shows them: one that does is put on the view from `end`, or on nothing
    /// where no such view can be. The game's own word of the coarser view comes by a round
    /// and may be behind this.
    fn show_none_of_the_levels_before(&mut self, maker: &dyn StreamedTextureMaker, texture: u64, end: u32, hears: &dyn HearsTheEntries) {
        for (_, shown) in &mut self.shown_after {
            let before = shown.len();
            shown.retain(|(of, shown)| *of != texture || shown.is_none_or(|shown| shown.first_level >= end));
            *self
                .counts
                .entry("ENTRIES OF A ROUND DROPPED: THEIR LEVELS LEFT BEFORE THE ROUND'S LIST HAD RUN")
                .or_default() += (before - shown.len()) as u64;
        }
        let Some(made) = self.made.get_mut(&texture) else {
            return;
        };
        if made.shown.is_none_or(|shown| shown.first_level >= end) {
            return;
        }
        let level_count = made.texture.tile_counts.len() as u32;
        let coarser = (end < level_count)
            .then(|| made.views.get(&end).copied().or_else(|| maker.view_from(made.texture.handle, end)))
            .flatten();
        if let Some(view) = coarser {
            made.views.insert(end, view);
        }
        self.the_texture_shows(texture, coarser.map(|view| Shown::from(end, &view)), hears);
        self.count("entries put on a coarser view or on nothing before their levels left", 1);
    }

    /// The entries of the rounds whose lists are among those up to `finished` hold from now.
    /// Lets go what the lists up to `finished` were the last to use, and what the book says
    /// `may_go` after them: stagings, the tiles of levels that left, textures given back, and
    /// a heap with its last tile. A heap or a texture whose tiles were taken here goes one
    /// step later: the taking is work of the queue, so a list with nothing in it is submitted
    /// behind it (it comes back, for the book), and they go when that has run.
    pub fn let_go(
        &mut self,
        queue: &dyn ListsOfTheLayer,
        maker: &dyn StreamedTextureMaker,
        finished: ListNumber,
        may_go: Vec<MayGo>,
        hears: &dyn HearsTheEntries,
    ) -> Option<Written> {
        self.show_what_has_run(finished, hears);
        let (gone, staying) = std::mem::take(&mut self.going_after)
            .into_iter()
            .partition(|(list, _)| *list <= finished);
        self.going_after = staying;
        for (_, going) in gone {
            match going {
                Going::Staging(staging, byte_count) => self.a_staging_is_free(maker, (staging, byte_count)),
                Going::Heap(heap) => maker.let_a_heap_go(heap),
                Going::Texture(texture) => maker.let_a_texture_go(texture),
                Going::View(view) => maker.let_a_view_go(view),
            }
        }
        let mut going = Vec::new();
        for may_go in may_go {
            match may_go {
                MayGo::Levels { texture, levels } => {
                    self.show_none_of_the_levels_before(maker, texture, levels.end, hears);
                    if let Some(mut made) = self.made.remove(&texture) {
                        self.take_the_tiles(maker, &mut made, levels, &mut going);
                        self.made.insert(texture, made);
                    }
                }
                MayGo::Texture { texture } => {
                    self.show_none_of_the_levels_before(maker, texture, u32::MAX, hears);
                    let Some(made) = self.made.remove(&texture) else { continue };
                    let gone = match made.byte_count_to_keep(self.heap_byte_count / u64::from(self.heaps.tiles_in_a_heap())) {
                        Some(byte_count) => self.spare_textures.keep(made.description, byte_count, made),
                        None => vec![made],
                    };
                    for mut made in gone {
                        self.take_the_tiles(maker, &mut made, 0..u32::MAX, &mut going);
                        going.extend(made.views.values().map(|view| Going::View(view.handle)));
                        going.push(Going::Texture(made.texture.handle));
                    }
                }
            }
        }
        if going.is_empty() {
            return None;
        }
        let Some(behind_the_changes) = queue.commit(&ListRecorder::new().finish()) else {
            self.count("NOT LET GO: HEAPS OR TEXTURES, A LIST NOT TAKEN BY THE HOST", going.len() as u64);
            return None;
        };
        self.going_after.extend(going.into_iter().map(|going| (behind_the_changes, going)));
        Some(Written {
            list: behind_the_changes,
            textures: Vec::new(),
        })
    }

    fn take_the_tiles(&mut self, maker: &dyn StreamedTextureMaker, made: &mut Made, levels: Range<u32>, going: &mut Vec<Going>) {
        let level_count = made.texture.tile_counts.len() as u32;
        let levels = levels.start..levels.end.min(level_count);
        let taken: Vec<(u32, TileRun)> = levels_losing_tiles(&levels, made.texture.first_level_in_the_tail, level_count)
            .into_iter()
            .filter_map(|level| Some((level, made.tiles.remove(&level)?)))
            .collect();
        if taken.is_empty() {
            return;
        }
        let taken_levels: Vec<u32> = taken.iter().map(|(level, _)| *level).collect();
        maker.change_the_tiles(made.texture.handle, None, &[], &taken_levels);
        for (_, run) in taken {
            if self.heaps.give_back(run) == HeapAfterAGivingBack::Empty
                && let Some(heap) = self.heap_handles.remove(&run.heap)
            {
                going.push(Going::Heap(heap));
            }
        }
        self.count("changes of tiles, one a texture: levels losing tiles", 1);
    }

    /// The counts so far and what there is now.
    pub fn counts(&self) -> Vec<(&'static str, u64)> {
        let now = [
            ("textures of the device now", self.made.len() as u64),
            ("textures kept for the next alike now", self.spare_textures.count()),
            ("stagings kept for the next now", self.spare_stagings.count()),
            ("heaps now", self.heaps.heap_count() as u64),
            (
                "going when a list has run: stagings, heaps, textures",
                self.going_after.len() as u64,
            ),
        ];
        self.counts.iter().map(|(what, count)| (*what, *count)).chain(now).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    const GAMES_TEXTURE: u64 = 0x7000;
    /// Eleven levels of 4 bytes a texel from 1024 by 1024; the tail from level 5.
    const WHOLE: WholeTexture = WholeTexture {
        level_count: 11,
        byte_count: 5_592_404,
    };
    const DESCRIPTION: StreamedTextureDescription = StreamedTextureDescription {
        pixel_format_metal_number: 70,
        width: 1024,
        height: 1024,
        mip_count: 11,
        layer_count: 1,
        depth: 1,
    };

    const SMALL: StreamedTextureDescription = StreamedTextureDescription {
        width: 32,
        height: 32,
        mip_count: 6,
        ..DESCRIPTION
    };

    /// A maker that makes nothing and writes down what it was asked.
    #[derive(Debug, Default)]
    struct Asked {
        log: RefCell<Vec<String>>,
        newest_handle: Cell<u64>,
        committed: Cell<u64>,
        finished: Cell<u64>,
        refuses_heaps: Cell<bool>,
        stagings: RefCell<Vec<Vec<u8>>>,
        lists: RefCell<Vec<Vec<Command>>>,
        entries_heard: RefCell<Vec<(u64, Option<HeapEntry>)>>,
        allocated: Cell<u64>,
    }

    impl HearsTheEntries for Asked {
        fn the_entry_of_a_texture_is_now(&self, texture: u64, entry: Option<HeapEntry>) {
            self.log
                .borrow_mut()
                .push(format!("entry of {texture}: {:?}", entry.map(|entry| entry.texture_id)));
            self.entries_heard.borrow_mut().push((texture, entry));
        }
    }

    impl Asked {
        fn handle(&self) -> u64 {
            self.newest_handle.set(self.newest_handle.get() + 1);
            self.newest_handle.get()
        }

        fn log(&self) -> Vec<String> {
            self.log.take()
        }
    }

    impl StreamedTextureMaker for Asked {
        fn tile_measures(&self) -> Option<(bool, u64)> {
            Some((true, 16 << 10))
        }

        fn memory_of_the_device(&self) -> Option<DeviceMemory> {
            Some(DeviceMemory {
                allocated: self.allocated.get(),
                recommended_working_set: 16 << 30,
            })
        }

        fn texture(&self, description: StreamedTextureDescription) -> Option<MadeTexture> {
            assert!([DESCRIPTION, SMALL].contains(&description));
            let handle = TextureHandle(self.handle());
            self.log.borrow_mut().push(format!("texture {}", handle.0));
            if description == SMALL {
                // Plain: it has no tiles of a heap.
                return Some(MadeTexture {
                    handle,
                    first_level_in_the_tail: SMALL.mip_count,
                    tile_counts: vec![0; SMALL.mip_count as usize],
                });
            }
            Some(MadeTexture {
                handle,
                first_level_in_the_tail: 5,
                tile_counts: vec![256, 64, 16, 4, 1, 1, 0, 0, 0, 0, 0],
            })
        }

        fn texture_over_pages(&self, _: StreamedTextureDescription) -> Option<MadeTexture> {
            None
        }

        fn map_pages(&self, textures: &[PagesOfATexture]) -> Vec<bool> {
            vec![false; textures.len()]
        }

        fn let_a_texture_go(&self, texture: TextureHandle) {
            self.log.borrow_mut().push(format!("texture {} goes", texture.0));
        }

        fn let_a_view_go(&self, view: TextureHandle) {
            self.log.borrow_mut().push(format!("texture {} goes", view.0));
        }

        fn heap(&self, tile_count: u32) -> Option<HeapHandle> {
            if self.refuses_heaps.get() {
                return None;
            }
            let handle = self.handle();
            self.log.borrow_mut().push(format!("heap {handle} of {tile_count}"));
            Some(HeapHandle(handle))
        }

        fn let_a_heap_go(&self, heap: HeapHandle) {
            self.log.borrow_mut().push(format!("heap {} goes", heap.0));
        }

        fn change_the_tiles(&self, texture: TextureHandle, heap: Option<HeapHandle>, gives: &[TilesOfALevel], taken_levels: &[u32]) {
            let gives: Vec<(u32, u32)> = gives.iter().map(|give| (give.level, give.first_tile)).collect();
            let heap = heap.map(|heap| heap.0);
            self.log.borrow_mut().push(format!(
                "tiles of {}: heap {heap:?} gives {gives:?} takes {taken_levels:?}",
                texture.0
            ));
        }

        fn staging(&self, byte_count: usize) -> Option<Staging> {
            let mut stagings = self.stagings.borrow_mut();
            stagings.push(vec![0; byte_count]);
            let bytes = NonNull::new(stagings.last_mut().expect("pushed").as_mut_ptr()).expect("of a vector");
            let buffer = BufferHandle(self.handle());
            self.log.borrow_mut().push(format!("staging {} of {byte_count}", buffer.0));
            Some(Staging { buffer, bytes })
        }

        fn let_a_staging_go(&self, staging: BufferHandle) {
            self.log.borrow_mut().push(format!("staging {} goes", staging.0));
        }

        fn view_from(&self, texture: TextureHandle, first_level: u32) -> Option<MadeView> {
            let handle = TextureHandle(self.handle());
            self.log
                .borrow_mut()
                .push(format!("view {} of {} from {first_level}", handle.0, texture.0));
            Some(MadeView {
                handle,
                resource_id: 0x1000 + handle.0,
            })
        }
    }

    impl ListsOfTheLayer for Asked {
        fn commit(&self, list: &RecordedList) -> Option<ListNumber> {
            self.lists
                .borrow_mut()
                .push(crate::list::read_list(list.words(), 0).expect("a list"));
            self.committed.set(self.committed.get() + 1);
            Some(ListNumber(self.committed.get()))
        }

        fn finished_up_to(&self) -> ListNumber {
            ListNumber(self.finished.get())
        }

        fn handed_in_up_to(&self) -> ListNumber {
            self.finished_up_to()
        }
    }

    fn rows(levels: Range<u32>) -> Vec<RowsOfALevel> {
        levels
            .map(|level| {
                let side = 1024 >> level;
                RowsOfALevel {
                    level,
                    layer: 0,
                    size: [side, side],
                    row_byte_count: side * 4,
                    row_count: side,
                    slice_count: 1,
                }
            })
            .collect()
    }

    /// Both halves, as one thread would drive them.
    struct Ours {
        said: StreamedTexturesSaid,
        made: StreamedTexturesMade,
    }

    impl Ours {
        fn new() -> Self {
            Self {
                said: StreamedTexturesSaid::new(),
                made: StreamedTexturesMade::new(512, 512 * (16 << 10)),
            }
        }

        fn view_written_from(&mut self, first_level: u32) -> Option<ToBring> {
            self.said.view_written_from(GAMES_TEXTURE, first_level, || WHOLE)
        }

        /// One round with one bringing, every byte of level `n` written as `n`.
        fn bring(&mut self, maker: &Asked, to_bring: &ToBring) {
            let mut round = Round::default();
            let rows = rows(to_bring.levels.clone());
            if !self.made.bring(maker, &mut round, to_bring, DESCRIPTION, &rows, |staging| {
                staging.fill(|level, bytes| bytes.fill(level.level as u8))
            }) {
                self.said.not_brought(to_bring, &to_bring.levels);
            }
            if let Some(written) = self.made.commit(maker, maker, round) {
                self.said.written(&written);
            }
        }

        fn lists_have_run(&mut self, maker: &Asked) {
            let finished = maker.finished_up_to();
            let may_go = self.said.lists_have_run(finished);
            if let Some(written) = self.made.let_go(maker, maker, finished, may_go, maker) {
                self.said.written(&written);
            }
        }
    }

    #[test]
    fn the_first_view_makes_the_texture_and_brings_its_levels_in_one_change_and_one_list() {
        let maker = Asked::default();
        let mut ours = Ours::new();
        let to_bring = ours.view_written_from(4).expect("the first view brings");
        assert_eq!(to_bring.levels, 4..11);
        ours.bring(&maker, &to_bring);
        // Level 4 and the tail, which is given as level 5: two tiles of a heap begun for them.
        let bytes: usize = rows(4..11).iter().map(RowsOfALevel::byte_count).sum();
        assert_eq!(
            maker.log(),
            vec![
                "texture 1".to_string(),
                format!("staging 2 of {}", staging_byte_count(bytes)),
                "heap 3 of 512".to_string(),
                "tiles of 1: heap Some(3) gives [(4, 0), (5, 1)] takes []".to_string(),
            ]
        );
        let lists = maker.lists.borrow();
        assert_eq!(lists.len(), 1);
        assert!(matches!(lists[0][0], Command::Barrier(barrier) if barrier.after_stages == Stages::RESOURCE_STATE));
        // The rows of the levels follow each other in the staging, the finest first.
        let Command::CopyBufferToTexture { source, size, target, .. } = lists[0][2] else {
            panic!("a copy for each level after the barrier");
        };
        assert_eq!(source.bytes.first_byte, 64 * 64 * 4);
        assert_eq!((source.row_byte_count, source.image_byte_count), (32 * 4, 32 * 32 * 4));
        assert_eq!((size, target.mip_level, target.texture), ([32, 32, 1], 5, TextureHandle(1)));
        assert_eq!(lists[0].len(), 1 + 7);
        let staging = &maker.stagings.borrow()[0];
        assert_eq!((staging[0], staging[64 * 64 * 4], staging[bytes - 1]), (4, 5, 10));
    }

    #[test]
    fn levels_leave_after_the_list_that_wrote_them_and_the_heap_one_step_later() {
        let maker = Asked::default();
        let mut ours = Ours::new();
        let coarse = ours.view_written_from(6).expect("brings");
        ours.bring(&maker, &coarse);
        let fine = ours.view_written_from(3).expect("brings the finer levels alone");
        assert_eq!(fine.levels, 3..6);
        ours.bring(&maker, &fine);
        maker.log();
        // The view goes back; the list that wrote the levels (the second) has not run.
        assert_eq!(ours.view_written_from(6), None);
        maker.finished.set(1);
        ours.lists_have_run(&maker);
        // Its staging is kept for the next: nothing goes.
        assert_eq!(maker.log(), Vec::<String>::new());
        maker.finished.set(2);
        ours.lists_have_run(&maker);
        // Levels 3 and 4 lose their tiles; the tail stays, with the heap.
        assert_eq!(maker.log(), vec!["tiles of 1: heap None gives [] takes [3, 4]"]);

        // Given back: the tail goes, then a list with nothing, and behind it heap and texture.
        ours.said.given_back(GAMES_TEXTURE);
        ours.lists_have_run(&maker);
        assert_eq!(maker.log(), vec!["tiles of 1: heap None gives [] takes [5]"]);
        assert_eq!(maker.committed.get(), 3);
        ours.lists_have_run(&maker);
        assert_eq!(maker.log(), Vec::<String>::new());
        maker.finished.set(3);
        ours.lists_have_run(&maker);
        assert_eq!(maker.log(), vec!["heap 3 goes", "texture 1 goes"]);
    }

    #[test]
    fn an_entry_holds_when_the_list_that_brought_its_levels_has_run() {
        let maker = Asked::default();
        let mut ours = Ours::new();
        let coarse = ours.view_written_from(6).expect("brings");
        let texture = coarse.texture;
        let mut round = Round::default();
        assert!(
            ours.made
                .bring(&maker, &mut round, &coarse, DESCRIPTION, &rows(6..11), |staging| staging.fill(|_, bytes| bytes.fill(0)))
        );
        ours.made.show(&maker, &mut round, texture, Some(6));
        let written = ours.made.commit(&maker, &maker, round).expect("a list");
        ours.said.written(&written);
        // Committed, not run: a program still finds nothing, and nobody was told.
        ours.lists_have_run(&maker);
        assert_eq!((ours.made.entry_of(texture), maker.entries_heard.borrow().len()), (None, 0));
        maker.finished.set(1);
        ours.lists_have_run(&maker);
        let from_6 = ours.made.entry_of(texture).expect("run");
        assert_eq!((from_6.address, from_6.metadata), (0, 0));
        assert_eq!(*maker.entries_heard.borrow(), [(texture, Some(from_6))]);

        // A finer view: the entry before stands until the finer levels' list has run.
        let fine = ours.view_written_from(3).expect("brings");
        let mut round = Round::default();
        assert!(
            ours.made
                .bring(&maker, &mut round, &fine, DESCRIPTION, &rows(3..6), |staging| staging.fill(|_, bytes| bytes.fill(0)))
        );
        ours.made.show(&maker, &mut round, texture, Some(3));
        let written = ours.made.commit(&maker, &maker, round).expect("a list");
        ours.said.written(&written);
        // A round without a list behind it waits for the one in front: the order of the
        // game's words is the order of the entries.
        let mut round = Round::default();
        ours.made.show(&maker, &mut round, texture, None);
        ours.made.commit(&maker, &maker, round);
        ours.lists_have_run(&maker);
        assert_eq!(ours.made.entry_of(texture), Some(from_6));
        maker.finished.set(2);
        ours.lists_have_run(&maker);
        assert_eq!(ours.made.entry_of(texture), None);
        let heard = maker.entries_heard.borrow();
        assert_eq!(heard.len(), 3);
        assert_ne!(heard[1].1.expect("the finer view").texture_id, from_6.texture_id);
    }

    #[test]
    fn an_entry_leaves_the_levels_that_go_before_their_tiles_are_taken() {
        let maker = Asked::default();
        let mut ours = Ours::new();
        let fine = ours.view_written_from(3).expect("brings");
        let texture = fine.texture;
        let mut round = Round::default();
        assert!(
            ours.made
                .bring(&maker, &mut round, &fine, DESCRIPTION, &rows(3..11), |staging| staging.fill(|_, bytes| bytes.fill(0)))
        );
        ours.made.show(&maker, &mut round, texture, Some(3));
        let written = ours.made.commit(&maker, &maker, round).expect("a list");
        ours.said.written(&written);
        maker.finished.set(1);
        ours.lists_have_run(&maker);
        let from_3 = ours.made.entry_of(texture).expect("run");
        // The game writes the coarser view; the round that would show it has not come when
        // the book lets the finer levels go.
        assert_eq!(ours.view_written_from(4), None);
        maker.log();
        ours.lists_have_run(&maker);
        let from_4 = ours.made.entry_of(texture).expect("the coarser view");
        assert_ne!(from_4.texture_id, from_3.texture_id);
        let log = maker.log();
        let told = log.iter().position(|line| line.starts_with("entry of")).expect("told");
        let taken = log.iter().position(|line| line.starts_with("tiles of")).expect("tiles taken");
        assert!(told < taken, "{log:?}");

        // Given back: nothing is shown before the texture's tiles are taken.
        ours.said.given_back(GAMES_TEXTURE);
        maker.log();
        ours.lists_have_run(&maker);
        assert_eq!(ours.made.entry_of(texture), None);
        let log = maker.log();
        assert_eq!(
            log.first().map(String::as_str),
            Some(format!("entry of {texture}: None").as_str()),
            "{log:?}"
        );
    }

    #[test]
    fn the_views_of_a_texture_go_with_it() {
        let maker = Asked::default();
        let mut ours = Ours::new();
        let coarse = ours.view_written_from(6).expect("brings");
        let mut round = Round::default();
        assert!(
            ours.made
                .bring(&maker, &mut round, &coarse, DESCRIPTION, &rows(6..11), |staging| staging.fill(|_, bytes| bytes.fill(0)))
        );
        ours.made.show(&maker, &mut round, coarse.texture, Some(6));
        if let Some(written) = ours.made.commit(&maker, &maker, round) {
            ours.said.written(&written);
        }
        ours.said.given_back(GAMES_TEXTURE);
        maker.finished.set(1);
        ours.lists_have_run(&maker);
        maker.finished.set(2);
        ours.lists_have_run(&maker);
        let log = maker.log();
        let view = log.iter().position(|line| line == "texture 4 goes").expect("the view goes");
        let texture = log.iter().position(|line| line == "texture 1 goes").expect("the texture goes");
        assert!(view < texture, "{log:?}");
    }

    /// Brings a texture that is all in one tile, as the small ones the game makes in each
    /// frame are, and shows it.
    fn bring_and_show(ours: &mut Ours, maker: &Asked, games_texture: u64) -> u64 {
        let to_bring = ours.said.view_written_from(games_texture, 0, || WHOLE).expect("brings");
        let mut round = Round::default();
        assert!(ours.made.bring(maker, &mut round, &to_bring, SMALL, &rows(5..11), |staging| {
            staging.fill(|_, bytes| bytes.fill(0))
        }));
        ours.made.show(maker, &mut round, to_bring.texture, Some(0));
        let written = ours.made.commit(maker, maker, round).expect("a list");
        ours.said.written(&written);
        to_bring.texture
    }

    #[test]
    fn a_small_texture_given_back_is_the_next_alike_and_only_when_its_lists_have_run() {
        let maker = Asked::default();
        let mut ours = Ours::new();
        let first = bring_and_show(&mut ours, &maker, 1);
        maker.finished.set(1);
        ours.lists_have_run(&maker);
        let entry = ours.made.entry_of(first);
        assert!(entry.is_some());
        ours.said.given_back(1);
        // Not let go yet: one made now is another.
        let second = bring_and_show(&mut ours, &maker, 2);
        assert_ne!(ours.made.handle_of(first), ours.made.handle_of(second));
        maker.finished.set(2);
        ours.lists_have_run(&maker);
        assert_eq!((ours.made.entry_of(first), ours.made.handle_of(first)), (None, None));

        maker.log();
        let third = bring_and_show(&mut ours, &maker, 3);
        // The device is asked for nothing: texture, tiles, view and staging are there.
        assert_eq!(maker.log(), Vec::<String>::new());
        // It shows nothing of the one before until its own rows are there.
        assert_eq!(ours.made.entry_of(third), None);
        maker.finished.set(3);
        ours.lists_have_run(&maker);
        assert_eq!(ours.made.entry_of(third), entry);
    }

    #[test]
    fn a_large_staging_is_as_large_as_asked_and_goes() {
        assert_eq!(staging_byte_count(49_000), 64 << 10);
        assert_eq!(staging_byte_count((1 << 20) + 1), (1 << 20) + 1);
        let maker = Asked::default();
        let mut ours = Ours::new();
        let to_bring = ours.view_written_from(0).expect("brings");
        ours.bring(&maker, &to_bring);
        maker.log();
        maker.finished.set(1);
        ours.lists_have_run(&maker);
        assert_eq!(maker.log(), vec!["staging 2 goes"]);
    }

    #[test]
    fn levels_the_view_left_before_they_were_brought_are_not_brought() {
        let maker = Asked::default();
        let mut ours = Ours::new();
        let coarse = ours.view_written_from(6).expect("brings");
        ours.bring(&maker, &coarse);
        let fine = ours.view_written_from(2).expect("brings");
        assert_eq!(ours.said.still_to_bring(&fine), Some(2..6));
        assert_eq!(ours.view_written_from(4), None);
        maker.finished.set(1);
        ours.lists_have_run(&maker);
        assert_eq!(ours.said.still_to_bring(&fine), Some(4..6));
    }

    #[test]
    fn a_texture_is_made_by_the_first_levels_that_come_and_once() {
        let maker = Asked::default();
        let mut ours = Ours::new();
        // The first note of the texture is left before it is brought: the device has no
        // texture yet when the next one comes.
        let left = ours.view_written_from(6).expect("brings");
        assert_eq!(left.levels, 6..11);
        let finer = ours.view_written_from(4).expect("brings the finer levels");
        maker.refuses_heaps.set(true);
        ours.bring(&maker, &finer);
        maker.refuses_heaps.set(false);
        // Made at that try, though no heap came for its levels; the next try makes none again.
        let again = ours.view_written_from(4).expect("asked again: they were not brought");
        ours.bring(&maker, &again);
        let made = maker.log.borrow().iter().filter(|line| line.starts_with("texture ") && !line.ends_with("goes")).count();
        assert_eq!(made, 1);
        assert_eq!(ours.made.counts.get("levels brought").copied(), Some(2));
    }

    #[test]
    fn a_texture_at_the_address_of_one_given_back_is_another() {
        let maker = Asked::default();
        let mut ours = Ours::new();
        let first = ours.view_written_from(6).expect("brings");
        ours.said.given_back(GAMES_TEXTURE);
        let second = ours.view_written_from(6).expect("brings");
        assert_ne!(first.texture, second.texture);
        // The first was given back before it was brought: nothing of it is to bring.
        ours.lists_have_run(&maker);
        assert_eq!(ours.said.still_to_bring(&first), None);
        assert_eq!(ours.said.still_to_bring(&second), Some(6..11));
    }

    #[test]
    fn levels_without_a_heap_are_not_brought_and_are_asked_for_again() {
        let maker = Asked::default();
        maker.refuses_heaps.set(true);
        let mut ours = Ours::new();
        let to_bring = ours.view_written_from(6).expect("brings");
        ours.bring(&maker, &to_bring);
        assert_eq!(maker.log(), vec!["texture 1", "staging 2 of 16384"]);
        assert!(ours.made.counts().contains(&("NOT BROUGHT: THE DEVICE MADE NO HEAP", 1)));
        assert_eq!(maker.committed.get(), 0);
        maker.refuses_heaps.set(false);

        // No room on the device: no heap is asked for at all.
        maker.allocated.set(15 << 30);
        let again = ours.view_written_from(6).expect("the book was turned back");
        assert_eq!(again.levels, 6..11);
        ours.bring(&maker, &again);
        // The staging of the first try serves again.
        assert_eq!(maker.log(), Vec::<String>::new());
        assert!(
            ours.made
                .counts()
                .contains(&("not brought: the device has no room for another heap", 1))
        );
        maker.allocated.set(0);

        let finer = ours.view_written_from(4).expect("brings");
        assert_eq!(finer.levels, 4..11);
        ours.bring(&maker, &finer);
        assert_eq!(maker.log()[1], "heap 4 of 512");
    }
}
