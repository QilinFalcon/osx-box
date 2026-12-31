//! The streamed textures of the layer in the running game: every texture whose bytes come
//! from the game's memory. The game's calls are noted in the game's own call (`notes`); a
//! thread of the layer's brings what was noted (`bringing`), or shows it where it lies
//! (`in_place`); `described` is how a texture of
//! the game's is made and read, `report` the rows.
//!
//! This file holds what those share: the places, the notes and the state behind the one lock,
//! and the turning on.
//!
//! **What orders a list with levels before a list that reads the texture:** the commit gives
//! the list's number in the order of submission, and an entry changes only in a list
//! submitted behind that number (`graphics_layer_metal::streamed_texture_book`).
//!
//! A streamed texture is acted on only once a take-in or a swap-in named it; a texture whole
//! at its making once its view is built outside the game's deciding of streamed requests.
//!
//! WHAT GOES WHEN: the rows go with the reports of the layer; the rows in
//! capitals become an end of the game then.
use records_of_views::RecordsOfViews;
use super::answering::LocatedGame;
use crate::memory::pieces::Piece;
use crate::pass::bound::ResourceObject;
use crate::pass::host::BytesOfTheGame;
use crate::platform::list_of_its_own::ListOfItsOwn;
use crate::report::StageReport;
use crate::resources::places::PlacesError;
use crate::resources::resource::{ResourcePlaces, read_resource};
use crate::resources::rows_in_pieces::boxes_of_a_level;
use crate::resources::streamed_levels::{
    LaidOut, LevelLayout, NotStreamedLevels, StreamedLevelPlaces, read_streamed_levels, untile_a_level_of_the_game,
};
use crate::resources::streamed_views::{StreamedViewPlaces, byte_count_of_the_memory, is_the_view_of, record_of_the_view};
use crate::resources::texture::TexturePlaces;
use crate::resources::texture_memory::{TextureMemoryPlaces, read_texture_memory};
use crate::resources::texture_origin::{
    GivenWithATexture, HowATextureWasMade, TextureOriginPlaces, WorkOfTheGpu, read_how_it_was_made, read_memory_given, read_work_of_the_gpu,
};
use crate::translation::streamed_formats::format_of_a_streamed_texture;
use graphics_layer_metal::list::{BufferHandle, RecordedList};
use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::streamed_texture::{DeviceLacks, STREAMED_TEXTURE_PAGE_SIZE, StreamedTextureDescription, what_the_device_lacks};
use graphics_layer_metal::streamed_texture_book::{ListNumber, WholeTexture};
use graphics_layer_metal::streamed_textures_of_the_layer::{
    BoxOfALevel, ListsOfTheLayer, Round, RowsOfALevel, RowsToFill, StreamedTextureMaker, StreamedTexturesMade, StreamedTexturesSaid, ToBring,
    Written,
};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use graphics_layer_metal::fast_hash::{Map as HashMap, Set as HashSet};
use std::ops::Range;
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

mod bringing;
mod described;
mod held_for_the_games_lists;
mod in_place;
mod notes;
mod records_of_views;
mod report;
mod trace;
#[cfg(test)]
mod tests;

use bringing::{bring_forever, hands};
use described::Described;
pub use notes::{
    NOT_BROUGHT_YET, PlacedByTheDevice, a_texture_is_given_back, a_texture_is_named, a_texture_was_made, a_view_is_about_to_be_built,
    a_view_is_built, a_view_is_written_as_nothing, a_view_is_written_from, is_a_texture_of_the_layers, texture_of_the_record,
    the_cpu_may_have_written, the_device_placed, memory_is_taken_away, the_memory_of_a_texture_is_about_to_change,
    wait_until_it_stands,
};
use report::Spent;
use trace::{Brought, Trace};

pub const NAME: &str = "streamed_textures_of_the_layer";

/// The size of every heap of tiles. It was 256 MiB by the census (`docs/textures/texture-loading.md` 7.8), when
/// every streamed texture was a copy in these heaps. Since most are the game's own pages, about 100 MiB of copies
/// stand at once (run memory-s-5: 106 MiB in two heaps of 256), and the largest of them is 48 MiB.
const HEAP_BYTE_COUNT: u64 = 64 << 20;
/// The most bringings one list holds.
const MOST_BRINGINGS_IN_A_ROUND: usize = 64;
/// How many threads untile the levels of a round. The user's choice, to be measured on a drive
/// against the processor the game needs itself.
const HANDS: usize = 4;
/// How long the bringing thread rests when nothing is noted, before it looks again for what
/// the lists that have run let go.
const REST_WITHOUT_NOTES: Duration = Duration::from_millis(50);
/// The same while pages of the game's are held for lists that may read them.
const REST_WITH_PAGES_HELD: Duration = Duration::from_millis(4);
/// How often the bringing thread asks whether the list the entries wait for has run, while
/// nothing is noted. A choice: short against a frame.
const LOOK_WHETHER_A_LIST_HAS_RUN_AFTER: Duration = Duration::from_millis(1);
/// How long notes wait for room before they are tried again though nothing of ours was let go:
/// others free memory of the device too.
const ASK_FOR_ROOM_AGAIN_AFTER: Duration = Duration::from_secs(1);

/// Where the game keeps what a streamed texture is described by. From discovery.
struct Places {
    textures: TexturePlaces,
    resources: ResourcePlaces,
    levels: StreamedLevelPlaces,
    views: StreamedViewPlaces,
    memories: TextureMemoryPlaces,
    origins: TextureOriginPlaces,
}

impl Places {
    fn of(game: &LocatedGame<'_>) -> Result<Self, PlacesError> {
        Ok(Self {
            textures: TexturePlaces::from_fields(|field| game.field(field))?,
            resources: ResourcePlaces::from_fields(|field| game.field(field))?,
            levels: StreamedLevelPlaces::from_fields(|field| game.field(field))?,
            views: StreamedViewPlaces::from_fields(|field| game.field(field))?,
            memories: TextureMemoryPlaces::from_fields(|field| game.field(field))?,
            origins: TextureOriginPlaces::from_fields(|field| game.field(field))?,
        })
    }
}

/// The name of a row with numbers of the game's in it, kept once for each: layer counts, format
/// numbers and the measures of volumes, a few of each.
fn kept_name(name: String) -> &'static str {
    static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(kept) = names.get(name.as_str()) {
        return kept;
    }
    let kept: &'static str = Box::leak(name.into_boxed_str());
    names.insert(kept);
    kept
}

/// Levels read out of the game's memory inside the game's call, level after level.
struct Untiled {
    description: StreamedTextureDescription,
    levels: Vec<(RowsOfALevel, Vec<u8>)>,
}

/// A view of a texture of the game's as the game wrote it, for the bringing thread: what a
/// program is to find from then on, and the levels to bring first.
struct Note {
    games_texture: usize,
    /// The layer's number of the texture.
    texture: u64,
    /// The first level the view shows; nothing for the record for "nothing".
    first_level: Option<u32>,
    written: Instant,
    bringing: Option<Bringing>,
}

/// Levels that are to be brought.
struct Bringing {
    to_bring: ToBring,
    /// The bytes of the game's memory they are read out of.
    lie_in: Range<usize>,
    /// Their rows, where the game came back for the texture before the bringing thread.
    untiled: Option<Untiled>,
}

/// A texture of the game's whose memory is read now, and the bytes read; one for each reading.
#[derive(Clone, Debug)]
struct BeingRead {
    games_texture: usize,
    bytes: Range<usize>,
    by: ReadBy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadBy {
    AThread,
    /// The list of the round that is being put together.
    TheNextList,
    /// Until this list has run.
    List(ListNumber),
}

impl BeingRead {
    fn has_ended(&self, finished: ListNumber) -> bool {
        matches!(self.by, ReadBy::List(list) if list <= finished)
    }
}

fn meet(one: &Range<usize>, other: &Range<usize>) -> bool {
    one.start < other.end && other.start < one.end
}

/// What the game's calls and the bringing thread share, behind one lock.
struct Shared {
    said: StreamedTexturesSaid,
    /// The textures a take-in or a swap-in named, until they are given back.
    named: HashSet<usize>,
    /// Of them, the textures that are whole from the building of their view: all their
    /// levels are brought at once and none leaves before the texture is given back.
    whole_from_their_view: HashSet<usize>,
    /// Of those, the ones whose levels a committed list has brought: said to
    /// `textures_of_the_game` as standing, so a copy can name them.
    standing: HashSet<usize>,
    /// The texture of the game's whose view is written into the record at each address, for
    /// every named texture whose view was written, until it is given back.
    records: RecordsOfViews,
    in_place: in_place::ViewsInPlace,
    noted: VecDeque<Note>,
    /// Notes whose levels the device had no room for, and the later notes of their textures,
    /// in the order they were noted. They go back in front of `noted` when something was let
    /// go, and once in a while.
    waiting_for_room: VecDeque<Note>,
    asked_for_room: Instant,
    being_read: Vec<BeingRead>,
    counts: BTreeMap<&'static str, u64>,
    /// Why the layer makes no streamed textures after all: what the device lacks. From then
    /// on nothing is noted.
    ended: Option<&'static str>,
    /// How long the game's calls waited for the bringing thread to end a read.
    waited_for_the_bringing: Spent,
    /// How long copies of the game's waited for a texture whole from its view to stand.
    waited_for_a_texture_to_stand: Spent,
    /// How long the game's calls untiled levels themselves.
    untiled_in_the_call: Spent,
    /// From the game's writing of a view that brought levels to the commit of their list:
    /// that long draws find the view before.
    from_a_rewrite_to_the_commit: Spent,
    /// From the same writing to the entry programs read: that list has run.
    from_a_rewrite_to_the_entry: Spent,
    /// What each committed round brought, until its list has run.
    not_shown: VecDeque<(ListNumber, Vec<Brought>)>,
    trace: Option<Trace>,
    /// How long rounds that brought something took: to give tiles and staging, to wait for
    /// the hands after that, to be committed.
    planning: Spent,
    waited_for_the_hands: Spent,
    committing: Spent,
    /// What the bringing thread counted, as of its last round.
    counts_of_the_bringing: Vec<(&'static str, u64)>,
    counts_in_place: Vec<(&'static str, u64)>,
}

impl Shared {
    fn nothing_is_noted(&self) -> bool {
        self.noted.is_empty() && !self.in_place.has_changes()
    }

    fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }
}

/// The host's place for a list of the layer's own, in the words of the Metal side.
struct Queue(&'static dyn ListOfItsOwn);

impl ListsOfTheLayer for Queue {
    fn commit(&self, list: &RecordedList) -> Option<ListNumber> {
        self.0.commit(list).map(|number| ListNumber(number.0))
    }

    fn finished_up_to(&self) -> ListNumber {
        ListNumber(self.0.finished_up_to().0)
    }

    fn handed_in_up_to(&self) -> ListNumber {
        ListNumber(self.0.handed_in_up_to().0)
    }
}

struct Layer {
    places: Places,
    maker: &'static (dyn StreamedTextureMaker + Sync),
    queue: Queue,
    shared: Mutex<Shared>,
    something_is_noted: Condvar,
    a_read_has_ended: Condvar,
    /// Told when a texture whole from its view stands; waits on `shared`.
    a_texture_stands: Condvar,
    /// Says to the one place that answers for the game's textures that the layer's texture
    /// stands for one of them; whether it was taken (`textures_of_the_game`).
    says_it_stands: fn(ResourceObject, TextureHandle) -> bool,
    /// The buffers of the pages that hold bytes of the game (`memory_of_the_game`).
    parts_to_copy: fn(BytesOfTheGame) -> Option<Vec<Piece>>,
    /// Where bytes of a section are known by; nothing for any other buffer.
    place_in_a_section: fn(BufferHandle, u64) -> Option<u64>,
    /// The memory the game handed in at the making of a texture that keeps no address of it
    /// and that nothing on the GPU writes, by the texture, until the texture is given back or
    /// another is made where it stood. Taken after `shared` where both are held.
    placed_at_their_making: Mutex<HashMap<usize, usize>>,
}

impl Layer {
    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn placed_at_their_making(&self) -> MutexGuard<'_, HashMap<usize, usize>> {
        self.placed_at_their_making.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The memory `texture` was placed in at its making, where the layer heard one.
    fn placed_in(&self, texture: ResourceObject) -> Option<usize> {
        self.placed_at_their_making().get(&texture.0).copied()
    }
}

static LAYER: OnceLock<Layer> = OnceLock::new();

impl Layer {
    fn new(places: Places, maker: &'static (dyn StreamedTextureMaker + Sync), queue: &'static dyn ListOfItsOwn) -> Self {
        Self {
            places,
            maker,
            queue: Queue(queue),
            shared: Mutex::new(Shared {
                said: StreamedTexturesSaid::new(),
                named: HashSet::default(),
                whole_from_their_view: HashSet::default(),
                standing: HashSet::default(),
                records: RecordsOfViews::default(),
                in_place: in_place::ViewsInPlace::default(),
                noted: VecDeque::new(),
                waiting_for_room: VecDeque::new(),
                asked_for_room: Instant::now(),
                being_read: Vec::new(),
                counts: BTreeMap::new(),
                ended: None,
                waited_for_the_bringing: Spent::default(),
                waited_for_a_texture_to_stand: Spent::default(),
                untiled_in_the_call: Spent::default(),
                from_a_rewrite_to_the_commit: Spent::default(),
                from_a_rewrite_to_the_entry: Spent::default(),
                not_shown: VecDeque::new(),
                trace: Trace::asked_for(),
                planning: Spent::default(),
                waited_for_the_hands: Spent::default(),
                committing: Spent::default(),
                counts_of_the_bringing: Vec::new(),
                counts_in_place: Vec::new(),
            }),
            something_is_noted: Condvar::new(),
            a_read_has_ended: Condvar::new(),
            a_texture_stands: Condvar::new(),
            says_it_stands: |texture, handle| {
                super::textures_of_the_game::TEXTURES.stands_for(texture, super::textures_in_the_heap::STREAMED, handle)
            },
            parts_to_copy: super::memory_of_the_game::parts_to_copy,
            place_in_a_section: super::memory_of_the_game::place_in_a_section,
            placed_at_their_making: Mutex::default(),
        }
    }
}

/// Whether discovery has every place of the game's that `turn_on` reads: asked before
/// anything is started, and of the game's file by the tests.
pub fn places_stand(game: &LocatedGame<'_>) -> Result<(), PlacesError> {
    Places::of(game).map(|_| ())
}

/// Turns the streamed textures of the layer on and starts the bringing thread.
pub fn turn_on(
    game: &LocatedGame<'_>,
    maker: Option<&'static (dyn StreamedTextureMaker + Sync)>,
    queue: Option<&'static dyn ListOfItsOwn>,
) -> Result<(), String> {
    let maker = maker.ok_or("nobody makes streamed textures for the layer")?;
    let queue = queue.ok_or("there is no place for a list of the layer's own")?;
    let layer = Layer::new(Places::of(game).map_err(|error| format!("{error:?}"))?, maker, queue);
    LAYER.set(layer).map_err(|_| "on already")?;
    let layer = LAYER.get().expect("set above");
    let hands = hands().map_err(|error| format!("no threads that untile: {error}"))?;
    std::thread::Builder::new()
        .name("seams streamed textures".to_string())
        .spawn(move || bring_forever(layer, &hands))
        .map_err(|error| format!("no bringing thread: {error}"))?;
    Ok(())
}

/// Whether the streamed textures of the layer were turned on.
pub fn is_on() -> bool {
    LAYER.get().is_some()
}

/// What became of the streamed textures of the layer so far; nothing while this is off.
pub fn report() -> Option<StageReport> {
    Some(LAYER.get()?.report())
}
