//! The book of the game's memory (`crate::memory`) in the running game: who tells it, who
//! asks it, and its report. Thin: every rule is the book's.
//!
//! **Who tells.** The game's memory is given by the host's loader, which stays the host's
//! (docs/goal.md). It passes on what the game did, and nothing it worked out
//! (`MemoryToldToTheLayer`): a commit, addresses taken away, a section of physical pages
//! taken and freed, a view of a section mapped. For a section it asks the layer first and
//! maps the game's views onto the pages the layer's buffer has.
//!
//! **Who asks.** A list that reads vertex or index bytes (`addresses_for_lists`), the heap of
//! views for the bytes and the typed views of its entries and for the pieces programs find
//! by address, and the ray structures for their inputs (`ray_inputs_of_the_book`).
//!
//! **When something goes.** At a moment of the recording of the game's lists
//! (`ListsOfTheGame::moment`), and to the device once the lists recorded by then have run
//! (`commits_may_have_run`, called after each round of paying). The look through all records
//! for typed views none shows is long (16 ms, measured in a run) and has a thread of its own:
//! the paying thread also commits the lists that waited for a value, and those wait for
//! nothing here.
use super::host::{MemoryOfTheHost, MemoryToldToTheLayer, SectionOfTheLayer};
use crate::memory::book::{BrokenRun, Counts, Device, GamesMemory, NoTypedView, NotForTheGpu, PieceForTheGpu, PieceSaid};
use crate::memory::how_bytes_lie::{HowBytesLie, PutAheadOfTime};
use crate::memory::pieces::{InABuffer, Piece};
use crate::memory::ranges::Range;
use crate::pass::games_memory_for_the_gpu::{AddressesByTheLayer, BytesRead, ReadAs};
use crate::pass::host::BytesOfTheGame;
use crate::platform::start::started;
use crate::report::{StageReport, count_name_kept_once};
use crate::submission::lists_of_the_game::Moment;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::library_memory::{MadeBuffer, MadeTexture, NoBufferOverPages, NoTextureBuffer, TexelsOfABuffer, TilesMapped};
use graphics_layer_metal::list::{BufferBytes, BufferHandle};
use graphics_layer_metal::native_library::{NativeLibrary, SharedBuffer};
use graphics_layer_metal::pixel_format::ColourPixelFormat;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, RwLockWriteGuard};
use std::thread::Thread;
use std::time::Instant;

/// The name of the report.
pub const NAME: &str = "memory_of_the_game";

/// Locked for a moment only, with no other lock taken inside.
static HOW_BYTES_LIE: LazyLock<Mutex<HowBytesLie>> = LazyLock::new(Mutex::default);

static MEMORY: RwLock<Option<GamesMemory<Box<dyn Device + Send + Sync>>>> = RwLock::new(None);

/// By `ReadAs`: vertices, indices, a record of a step.
static ADDRESSES_GIVEN: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// By `ReadAs`, then by `NotForTheGpu::ALL`.
static NOT_FOR_THE_GPU: [[AtomicU64; NotForTheGpu::ALL.len()]; 3] = [const { [const { AtomicU64::new(0) }; NotForTheGpu::ALL.len()] }; 3];
/// Told before the book stood: the layer was turned on after the game had memory.
static TOLD_WITHOUT_A_BOOK: AtomicU64 = AtomicU64::new(0);
static LONGEST_LOOK_IN_MICROSECONDS: AtomicU64 = AtomicU64::new(0);
/// The thread that looks through the records, asleep between the rounds of paying. One only: a look
/// ends before the next begins, which the rule of two looks counts on
/// (`crate::memory::typed_views`).
static LOOKING: OnceLock<Thread> = OnceLock::new();

impl Device for Box<dyn Device + Send + Sync> {
    unsafe fn buffer_over_pages(&self, bytes: BytesOfTheGame) -> Result<MadeBuffer, NoBufferOverPages> {
        // SAFETY: the caller's promise.
        unsafe { (**self).buffer_over_pages(bytes) }
    }

    fn section(&self, byte_count: u64) -> Option<SharedBuffer> {
        (**self).section(byte_count)
    }

    fn range_of_addresses(&self, byte_count: u64) -> Option<MadeBuffer> {
        (**self).range_of_addresses(byte_count)
    }

    fn longest_range_of_addresses(&self) -> u64 {
        (**self).longest_range_of_addresses()
    }

    unsafe fn map_tiles(&self, range: BufferHandle, section: Option<BufferHandle>, tiles: &[TilesMapped]) -> bool {
        // SAFETY: the caller's promise.
        unsafe { (**self).map_tiles(range, section, tiles) }
    }

    unsafe fn texture_buffer(&self, over: BufferHandle, texels: TexelsOfABuffer) -> Result<MadeTexture, NoTextureBuffer> {
        // SAFETY: the caller's promise.
        unsafe { (**self).texture_buffer(over, texels) }
    }

    unsafe fn make_resident(&self, buffer: BufferHandle) {
        // SAFETY: the caller's promise.
        unsafe { (**self).make_resident(buffer) }
    }

    unsafe fn give_back(&self, allocation: u64) {
        // SAFETY: the caller's promise.
        unsafe { (**self).give_back(allocation) }
    }
}

/// Each promise of `Device` is the library's own for the same call.
impl Device for &'static NativeLibrary {
    unsafe fn buffer_over_pages(&self, bytes: BytesOfTheGame) -> Result<MadeBuffer, NoBufferOverPages> {
        unsafe { NativeLibrary::buffer_over_pages(self, bytes.address, bytes.byte_count) }
    }

    fn section(&self, byte_count: u64) -> Option<SharedBuffer> {
        NativeLibrary::section(self, byte_count)
    }

    fn range_of_addresses(&self, byte_count: u64) -> Option<MadeBuffer> {
        NativeLibrary::range_of_addresses(self, byte_count)
    }

    fn longest_range_of_addresses(&self) -> u64 {
        NativeLibrary::longest_range_of_addresses(self)
    }

    unsafe fn map_tiles(&self, range: BufferHandle, section: Option<BufferHandle>, tiles: &[TilesMapped]) -> bool {
        unsafe { NativeLibrary::map_tiles(self, range, section, tiles) }
    }

    unsafe fn texture_buffer(&self, over: BufferHandle, texels: TexelsOfABuffer) -> Result<MadeTexture, NoTextureBuffer> {
        unsafe { NativeLibrary::texture_buffer(self, over, texels) }
    }

    unsafe fn make_resident(&self, buffer: BufferHandle) {
        unsafe { NativeLibrary::make_resident(self, buffer.0) }
    }

    unsafe fn give_back(&self, allocation: u64) {
        unsafe { NativeLibrary::give_back(self, allocation) }
    }
}

/// The book, to change it.
fn memory() -> RwLockWriteGuard<'static, Option<GamesMemory<Box<dyn Device + Send + Sync>>>> {
    // A panic under the lock leaves the book between two of its own calls: nothing half
    // written is read from it.
    MEMORY.write().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOn {
    /// `platform::start` has not run: there is no library to make buffers.
    TheLayerIsNotStarted,
    TheHostTellsNothingOfTheGamesMemory,
    OnAlready,
    NoThreadToLookThroughTheRecords,
}

/// From now on the book stands, and the host passes on what the game does with its memory.
/// To be called before the game commits memory the GPU reads: what the game did earlier is
/// not in the book.
pub fn turn_on(host: Option<MemoryOfTheHost>) -> Result<(), NotOn> {
    let queue = started().ok_or(NotOn::TheLayerIsNotStarted)?.queue;
    let host = host.ok_or(NotOn::TheHostTellsNothingOfTheGamesMemory)?;
    {
        let mut memory = memory();
        if memory.is_some() {
            return Err(NotOn::OnAlready);
        }
        *memory = Some(GamesMemory::new(Box::new(queue.library())));
    }
    let looking = std::thread::Builder::new()
        .name("seams looking for views".to_string())
        .spawn(look_whenever_one_is_due)
        .map_err(|_| NotOn::NoThreadToLookThroughTheRecords)?;
    LOOKING.get_or_init(|| looking.thread().clone());
    queue.before_every_commit(map_what_changed);
    (host.tell)(MemoryToldToTheLayer {
        reserved: a_reservation_stands,
        committed: a_commit_stands,
        taken_away: memory_is_taken_away,
        section_taken: a_section_is_taken,
        section_freed: a_section_is_freed,
        view_mapped: a_view_is_mapped,
        about_to_bring: super::pages_the_gpu_reads::bytes_are_about_to_come,
        brought: bytes_came_from_a_file,
    });
    Ok(())
}

/// The moment something is taken away at; before all lists where nobody records yet.
fn now() -> Moment {
    started().map_or(Moment::BEFORE_ALL_LISTS, |started| started.queues.lists.moment())
}

/// Runs `told` with the book. Nothing is taken from the heap of views here: a list recorded
/// before reads it when it runs (`commits_may_have_run` hides what left).
fn tell(told: impl FnOnce(&mut GamesMemory<Box<dyn Device + Send + Sync>>)) {
    match memory().as_mut() {
        Some(book) => told(book),
        None => drop(TOLD_WITHOUT_A_BOOK.fetch_add(1, Ordering::Relaxed)),
    }
}

fn a_reservation_stands(bytes: BytesOfTheGame) {
    tell(|book| book.a_reservation_stands(bytes));
}

/// The ranges show what the game has mapped by now. The book is held until the queue has it: a
/// commit that finds nothing changed is behind the change.
fn map_what_changed() {
    let changed = |book: &GamesMemory<_>| book.mappings_have_changed();
    if !MEMORY.read().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(changed) {
        return;
    }
    if let Some(book) = memory().as_mut() {
        book.map_what_changed();
    }
}

fn a_commit_stands(commit: BytesOfTheGame) {
    // SAFETY: the host tells a commit inside the game's call that made it, so the pages are
    // committed and stay so until that call returns.
    tell(|book| unsafe { book.a_commit_stands(commit) });
}

fn memory_is_taken_away(bytes: BytesOfTheGame) {
    super::streamed_textures_of_the_layer::memory_is_taken_away(bytes);
    how_bytes_lie().came(bytes.address, bytes.byte_count, None);
    let at = now();
    // SAFETY: the host tells before the pages go, inside the game's call: what is left of a
    // commit stays committed until that call returns.
    tell(|book| unsafe { book.memory_goes(bytes, at) });
}

fn a_section_is_taken(byte_count: u64) -> Option<SectionOfTheLayer> {
    let section = memory().as_mut()?.a_section_is_made(byte_count)?;
    let address = section.bytes.as_ptr() as u64;
    how_bytes_lie().a_section_is_made(section.buffer, BytesOfTheGame { address, byte_count });
    Some(SectionOfTheLayer {
        handle: section.buffer.0,
        bytes: address,
    })
}

fn a_section_is_freed(handle: u64) {
    how_bytes_lie().a_section_is_freed(BufferHandle(handle));
    let at = now();
    tell(|book| book.a_section_is_freed(BufferHandle(handle), at));
}

fn how_bytes_lie() -> MutexGuard<'static, HowBytesLie> {
    HOW_BYTES_LIE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The parts of `bytes` that the game's addresses show, each with where its bytes are known by.
fn parts_known_by_their_places(bytes: BytesOfTheGame) -> Vec<(u64, u64)> {
    let pieces = asked_of_the_shared_book(|book| Some(book.standing_in(bytes))).unwrap_or_default();
    let lie = how_bytes_lie();
    pieces.iter().map(|piece| (lie.place(piece.bytes.address, Some(InABuffer { buffer: piece.buffer, offset: piece.offset })), piece.bytes.byte_count)).collect()
}

/// Where `bytes` are known by, whether they are named by an address of the game's or by the
/// pages' own.
pub(super) fn places_of(bytes: BytesOfTheGame) -> Vec<std::ops::Range<u64>> {
    let shown = parts_known_by_their_places(bytes);
    let of = |(place, byte_count)| place..place + byte_count;
    shown.into_iter().chain([(bytes.address, bytes.byte_count)]).map(of).collect()
}

pub(super) fn bytes_came_from_a_file(bytes: BytesOfTheGame, put: Option<PutAheadOfTime>) {
    let places = places_of(bytes);
    let mut lie = how_bytes_lie();
    places.into_iter().for_each(|place| lie.came(place.start, place.end - place.start, put));
}

/// How the texture whose memory begins at `address` was put ahead of time.
pub fn how_bytes_lie_at(address: u64) -> Option<PutAheadOfTime> {
    let bytes = BytesOfTheGame { address, byte_count: 1 };
    let place = parts_known_by_their_places(bytes).first().map_or(address, |(place, _)| *place);
    how_bytes_lie().at(place)
}

pub(super) fn place_in_a_section(section: BufferHandle, offset: u64) -> Option<u64> {
    how_bytes_lie().place_in_a_section(InABuffer { buffer: section, offset })
}

fn a_view_is_mapped(view: BytesOfTheGame, section: u64, offset: u64) {
    if let Some(place) = place_in_a_section(BufferHandle(section), offset) {
        super::pages_the_gpu_reads::are_mapped_anew(place..place + view.byte_count);
    }
    let at = now();
    // SAFETY: as in `memory_is_taken_away`.
    tell(|book| {
        let _ = unsafe { book.a_view_stands(view, BufferHandle(section), offset, at) };
    });
}

/// The GPU may have run more commits: what was hidden before the lists that have now run
/// goes back, and what left the book before them is hidden from programs, with the book
/// not held.
pub fn commits_may_have_run() {
    let Some(started) = started() else { return };
    LOOKING.get().inspect(|looking| looking.unpark());
    let run = started.lists_run_by_now();
    let due = match memory().as_mut() {
        Some(book) => {
            book.let_go_what_has_run(run);
            book.due_to_be_hidden(run)
        }
        None => return,
    };
    if due.is_nothing() {
        return;
    }
    super::heap_of_views::hide(&due);
    let at = now();
    if let Some(book) = memory().as_mut() {
        book.is_hidden(due, at);
    }
}

/// For a thread of its own, woken after each round of paying.
fn look_whenever_one_is_due() {
    loop {
        std::thread::park();
        let_go_of_views_no_record_shows();
    }
}

/// Typed views that no record shows any more leave the book. The records are read with the
/// book not held.
fn let_go_of_views_no_record_shows() {
    if !memory().as_mut().is_some_and(GamesMemory::is_a_look_due) {
        return;
    }
    let begun = Instant::now();
    let Some(shown) = super::heap_of_views::typed_views_shown() else {
        return;
    };
    let at = now();
    if let Some(book) = memory().as_mut() {
        book.the_records_show(&shown, at);
    }
    LONGEST_LOOK_IN_MICROSECONDS.fetch_max(begun.elapsed().as_micros() as u64, Ordering::Relaxed);
}

/// What the book answers with nothing in it changed: threads that ask do not wait for each other.
fn asked_of_the_shared_book<Answer>(ask: impl FnOnce(&GamesMemory<Box<dyn Device + Send + Sync>>) -> Option<Answer>) -> Option<Answer> {
    MEMORY.read().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(ask)
}

/// Where the GPU has bytes of the game, all of them, resident. Asked at every draw, by every
/// thread that records: bytes in a buffer that is resident already are found with the book
/// shared, and only what changes the book (residency, a buffer over a run, a count of a
/// refusal) takes it alone.
pub fn for_the_gpu(bytes: BytesOfTheGame) -> Result<GpuAddress, NotForTheGpu> {
    if let Some(address) = asked_of_the_shared_book(|book| book.where_resident_already(bytes)) {
        return Ok(address);
    }
    memory().as_mut().ok_or(NotForTheGpu::InNoMemoryOfTheBook)?.for_the_gpu(bytes)
}

/// As `for_the_gpu`, for the bytes a view of the game's declares: cut where the game has no
/// memory behind them, and given with how many they are then.
pub fn for_the_gpu_as_far_as_memory_stands(bytes: BytesOfTheGame) -> Result<(GpuAddress, u64), NotForTheGpu> {
    if let Some(address) = asked_of_the_shared_book(|book| book.where_resident_already(bytes)) {
        return Ok((address, bytes.byte_count));
    }
    memory()
        .as_mut()
        .ok_or(NotForTheGpu::InNoMemoryOfTheBook)?
        .for_the_gpu_as_far_as_memory_stands(bytes)
}

/// The buffer that holds bytes of the game, all of them, and their first byte in it: for a
/// copy of a list, which names a buffer and not an address.
pub fn buffer_bytes(bytes: BytesOfTheGame) -> Result<BufferBytes, NotForTheGpu> {
    memory().as_mut().ok_or(NotForTheGpu::InNoMemoryOfTheBook)?.buffer_bytes(bytes)
}

/// The same of a buffer the processor shares: for a texture that lies on the game's memory.
pub(super) fn buffer_over_the_pages(bytes: BytesOfTheGame) -> Result<BufferBytes, NotForTheGpu> {
    memory().as_mut().ok_or(NotForTheGpu::InNoMemoryOfTheBook)?.buffer_over_the_pages(bytes)
}

/// The buffers of the pages that hold `bytes`, part after part, all resident
/// (`GamesMemory::parts_to_copy`).
pub(super) fn parts_to_copy(bytes: BytesOfTheGame) -> Option<Vec<Piece>> {
    asked_of_the_shared_book(|book| book.parts_to_copy_resident_already(bytes)).or_else(|| memory().as_mut()?.parts_to_copy(bytes))
}

/// The piece of the game's memory that holds the byte at `address`, resident.
/// The buffer of the book the byte at `address` lies in, where in it, and the bytes of the whole buffer.
pub(super) fn where_a_byte_lies(address: u64) -> Option<(u64, u64, u64)> {
    asked_of_the_shared_book(|book| book.buffer_holding(address)).map(|(buffer, at, byte_count)| (buffer.0, at, byte_count))
}

pub fn piece_for_the_gpu(address: u64) -> Option<PieceForTheGpu> {
    asked_of_the_shared_book(|book| book.piece_resident_already(address)).or_else(|| memory().as_mut()?.piece_for_the_gpu(address))
}

/// The range of the game's addresses the GPU has `address` in, if the game maps views there.
pub fn range_at(address: u64) -> Option<Range> {
    asked_of_the_shared_book(|book| book.range_at(address))
}

/// The id of the texture buffer a program reads a view with a format through.
pub fn typed_view(address: u64, texel_count: u64, format: ColourPixelFormat) -> Result<u64, NoTypedView> {
    let written = format.programs_may_write();
    if let Some(id) = asked_of_the_shared_book(|book| book.typed_view_made_already(address, texel_count, format, written)) {
        return Ok(id);
    }
    let not_held = NoTypedView::NotForTheGpu(NotForTheGpu::InNoMemoryOfTheBook);
    memory().as_mut().ok_or(not_held)?.typed_view(address, texel_count, format, written)
}

/// What a run asks for the bytes of the game its commands read.
pub fn addresses_for_lists() -> AddressesByTheLayer {
    AddressesByTheLayer::given_by(|BytesRead { bytes, read_as }| match for_the_gpu(bytes) {
        Ok(address) => {
            ADDRESSES_GIVEN[read_as as usize].fetch_add(1, Ordering::Relaxed);
            Some(address)
        }
        Err(why) => {
            NOT_FOR_THE_GPU[read_as as usize][why as usize].fetch_add(1, Ordering::Relaxed);
            None
        }
    })
}

/// For the tests of what records draws: a commit stands, with a buffer at `gpu_address`.
#[cfg(test)]
pub fn a_commit_stands_in_a_test(commit: BytesOfTheGame, gpu_address: u64) {
    use std::ptr::NonNull;

    struct AtAnAddress(u64);
    impl Device for AtAnAddress {
        unsafe fn buffer_over_pages(&self, bytes: BytesOfTheGame) -> Result<MadeBuffer, NoBufferOverPages> {
            Ok(MadeBuffer {
                buffer: BufferHandle(bytes.address),
                gpu_address: GpuAddress(self.0),
            })
        }
        fn range_of_addresses(&self, _: u64) -> Option<MadeBuffer> {
            None
        }
        fn longest_range_of_addresses(&self) -> u64 {
            0
        }
        unsafe fn map_tiles(&self, _: BufferHandle, _: Option<BufferHandle>, _: &[TilesMapped]) -> bool {
            false
        }
        fn section(&self, _: u64) -> Option<SharedBuffer> {
            Some(SharedBuffer {
                handle: BufferHandle(1),
                address: GpuAddress(self.0),
                bytes: NonNull::dangling(),
            })
        }
        unsafe fn texture_buffer(&self, _: BufferHandle, _: TexelsOfABuffer) -> Result<MadeTexture, NoTextureBuffer> {
            Err(NoTextureBuffer::RefusedByTheDevice)
        }
        unsafe fn make_resident(&self, _: BufferHandle) {}
        unsafe fn give_back(&self, _: u64) {}
    }
    let mut memory = memory();
    let book = memory.get_or_insert_with(|| GamesMemory::new(Box::new(AtAnAddress(gpu_address))));
    // SAFETY: this device touches no memory.
    unsafe { book.a_commit_stands(commit) };
}

fn rows_of(counts: Counts) -> Vec<(&'static str, u64)> {
    let mut rows = vec![
        ("buffers made over commits of the game", counts.buffers_over_commits),
        ("MiB of commits a buffer was made over", counts.bytes_of_buffers_over_commits >> 20),
        ("sections of physical pages made for the game", counts.sections_made),
        (
            "REFUSED: sections the device gave no buffer for",
            counts.sections_the_device_gave_none_for,
        ),
        ("sections the game freed", counts.sections_freed),
        ("ERROR: a free of a section the book does not hold", counts.frees_of_no_section),
        ("views of sections kept", counts.views_kept),
        (
            "views mapped where the same pages stood already (nothing changes)",
            counts.views_as_they_stood,
        ),
        ("REFUSED: views of no section of the book", counts.views_not_kept[0]),
        ("ERROR: views that do not lie inside their section", counts.views_not_kept[1]),
        ("buffers made resident at the first address asked", counts.buffers_made_resident),
        ("MiB made resident so", counts.bytes_made_resident >> 20),
        ("typed views made", counts.typed_views_made),
        ("typed views let go because no record showed them", counts.typed_views_shown_by_none),
        (
            "microseconds the longest look through the records took",
            LONGEST_LOOK_IN_MICROSECONDS.load(Ordering::Relaxed),
        ),
        ("given back after their last list", counts.given_back),
        ("pieces standing", counts.pieces),
        ("buffers standing", counts.buffers),
        ("typed views standing", counts.typed_views),
        ("waiting for lists to run", counts.waiting_for_lists),
        (
            "ERROR: told of memory before the book stood",
            TOLD_WITHOUT_A_BOOK.load(Ordering::Relaxed),
        ),
        (
            "bytes of a view given as far as the game has memory (the view declares more)",
            counts.cut_where_memory_ends,
        ),
        (
            "buffers made over runs of addresses no commit and no section holds whole",
            counts.buffers_over_runs,
        ),
        ("ranges of addresses for the game's reservations of blocks", counts.ranges),
        ("MiB of addresses in them", counts.bytes_of_ranges >> 20),
        ("REFUSED: parts of reservations without a range", counts.ranges_refused),
        ("runs of blocks mapped into ranges", counts.runs_of_tiles_mapped),
        ("runs of blocks taken out of ranges", counts.runs_of_tiles_unmapped),
        ("REFUSED: changes of the blocks of a range", counts.mappings_refused),
    ];
    for (why, asked) in NotForTheGpu::BROKEN.iter().zip(counts.runs_broken) {
        rows.push((count_name_kept_once(format!("bytes asked for and found {}", why.in_words())), asked));
    }
    for (why, refused) in NoBufferOverPages::ALL.iter().zip(counts.runs_without_a_buffer) {
        rows.push((
            count_name_kept_once(format!("REFUSED: runs of addresses without a buffer: {}", why.in_words())),
            refused,
        ));
    }
    for (why, refused) in NoBufferOverPages::ALL.iter().zip(counts.commits_without_a_buffer) {
        rows.push((
            count_name_kept_once(format!("REFUSED: parts of commits without a buffer: {}", why.in_words())),
            refused,
        ));
    }
    for (index, read_as) in [
        (ReadAs::Vertices, "vertices"),
        (ReadAs::Indices, "indices"),
        (ReadAs::ARecordOfAStep, "a record a step reads"),
    ] {
        let given = ADDRESSES_GIVEN[index as usize].load(Ordering::Relaxed);
        rows.push((count_name_kept_once(format!("addresses given to lists: {read_as}")), given));
        for why in NotForTheGpu::ALL {
            let refused = NOT_FOR_THE_GPU[index as usize][why as usize].load(Ordering::Relaxed);
            rows.push((count_name_kept_once(format!("REFUSED: {read_as}, {}", why.in_words())), refused));
        }
    }
    rows
}

fn piece_said(piece: PieceSaid) -> String {
    let PieceSaid {
        bytes,
        of_a_section,
        offset,
    } = piece;
    let what = if of_a_section { "a view of a section" } else { "part of a commit" };
    format!(
        "{what} at {:#x} of {:#x} bytes, {offset:#x} into its buffer",
        bytes.address, bytes.byte_count
    )
}

fn broken_said(why: NotForTheGpu, first: BrokenRun) -> String {
    format!(
        "first bytes {}: {:#x} of {:#x} bytes, {:#x} of them up to the end of {}; behind it {}",
        why.in_words(),
        first.asked.address,
        first.asked.byte_count,
        first.whole_byte_count,
        piece_said(first.before),
        first.after.map_or("nothing".to_string(), piece_said)
    )
}

/// The first bytes of each kind that were not whole in one buffer, with the pieces around
/// where they break.
fn first_broken_said(counts: &Counts) -> Option<String> {
    let said: Vec<String> = NotForTheGpu::BROKEN
        .iter()
        .zip(counts.first_broken)
        .filter_map(|(why, first)| Some(broken_said(*why, first?)))
        .collect();
    (!said.is_empty()).then(|| said.join(" | "))
}

/// Nothing while the book does not stand.
/// What the frame book writes in front of the uses of memory: the memory the GPU has at two addresses.
pub fn say_what_is_seen_twice(say: impl Fn(std::fmt::Arguments<'_>)) {
    let memory = MEMORY.read().unwrap_or_else(PoisonError::into_inner);
    let Some((twice, runs)) = memory.as_ref().map(GamesMemory::seen_twice) else { return };
    for (one, other) in twice {
        say(format_args!("TWICE {:x} {:x} bytes {:x}", one.bytes.address, other.bytes.address, one.bytes.byte_count));
    }
    for run in runs {
        say(format_args!("RUN {:x} bytes {:x}", run.address, run.byte_count));
    }
}

pub fn report() -> Option<StageReport> {
    let counts = memory().as_ref()?.counts();
    Some(StageReport {
        name: NAME.to_string(),
        counts: rows_of(counts),
        first_difference: first_broken_said(&counts),
    })
}
