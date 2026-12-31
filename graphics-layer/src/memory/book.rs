//! Which Metal buffer and which address: the one book of the game's memory for the GPU.
//!
//! **Who holds what.** Every buffer and every texture buffer the book has the device make is
//! held here by its handle, and the book alone gives it back: a buffer over a commit when
//! the game has taken the last of its bytes away, a section when the game frees it, a buffer
//! over a run and a texture buffer when a byte under it goes.
//!
//! **In what order one goes.** A list reads the heap of views when it runs, not when it is
//! recorded, so nothing is hidden from programs at the moment the game takes memory away:
//! a list recorded before still finds it. What leaves the book waits until every list
//! recorded by then has run, is then the caller's to hide from programs (`due_to_be_hidden`),
//! waits again until every list recorded up to the hiding has run (one of them may have
//! read the slot just before), and is given back (`is_hidden`, `let_go_what_has_run`).
//! Bytes of a section that stays are never hidden: the section's pages are there, as the
//! console's are.
//!
//! **A range.** Where the game maps views, the GPU has a range of addresses laid out as the
//! game's (`super::ranges`), and every address given for bytes in a view is one of it. What
//! is mapped there changes with the first commit after the game changed it, as on the console:
//! what the game takes away or maps anew is none the GPU still has to read, which the game sees to.
//!
//! **A run.** A texture buffer can be over no range. Where its bytes stand whole but in pages of
//! a section that do not follow each other, one more buffer is made: over the whole pages at the
//! game's own addresses, the same pages again. So are bytes that run from one commit into the next.
//!
//! **What protects the Mac.** An address is given only for bytes one buffer holds whole, and
//! the buffer is resident before the address is returned and stays so until it is given back.
//! Nothing is resident before that: memory the GPU never reads is never wired for it.
//! The GPU reads the pages a buffer was made over whatever the game maps there afterwards, so
//! a list recorded before the game took memory away reads what was there. A texture buffer
//! is given only with an id of its own, never 0.
use super::pieces::{InABuffer, NotInOneBuffer, Piece, Pieces};
use super::ranges::{Range, Ranges};
use super::runs::{OverARun, Runs};
use super::typed_views::{Looks, TypedViews};
use super::waiting::Waiting;
use crate::pass::host::BytesOfTheGame;
use crate::submission::lists_of_the_game::Moment;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::library_memory::{
    MadeBuffer, MadeTexture, NoBufferOverPages, NoTextureBuffer, TILE_BYTE_COUNT, TexelsOfABuffer, TilesMapped,
};
use graphics_layer_metal::list::{BufferBytes, BufferHandle};
use graphics_layer_metal::native_library::SharedBuffer;
use graphics_layer_metal::pixel_format::ColourPixelFormat;
use graphics_layer_metal::fast_hash::{Map as HashMap, Set as HashSet};
use std::ptr::NonNull;

/// A page of the Mac. A device with other pages makes no buffer over a run, and says so.
const PAGE_BYTE_COUNT: u64 = 0x4000;

/// A commit gets a buffer for every stretch of this many bytes of it, cut at multiples of it. Metal wires a
/// buffer whole the first time the GPU reads any byte of it, and the game commits far more than it writes
/// (of 1,278 MiB of one commit 362 were ever written), so one buffer over a whole commit made all of it real
/// memory. Bytes that cross from one stretch into the next are a run, as bytes from one commit into the next.
/// Nothing with `GRAPHICS_LAYER_COMMITS_WHOLE=1`: one buffer over the whole commit, as it was.
fn step_of_a_commit() -> Option<u64> {
    static STEP: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *STEP.get_or_init(|| (!std::env::var("GRAPHICS_LAYER_COMMITS_WHOLE").is_ok_and(|said| said == "1")).then_some(32 << 20))
}

/// Whoever makes and gives back on the GPU's side: the layer's native library in the game.
/// It does as it is told; the book holds what it made.
pub trait Device {
    /// A buffer over these pages, the same pages without a copy, in no residency set.
    ///
    /// # Safety
    /// The bytes are memory of this process that stays mapped during the call.
    unsafe fn buffer_over_pages(&self, bytes: BytesOfTheGame) -> Result<MadeBuffer, NoBufferOverPages>;
    /// A zeroed buffer of whole tiles that a range can show, in no residency set.
    fn section(&self, byte_count: u64) -> Option<SharedBuffer>;
    /// Addresses with nothing mapped, resident.
    fn range_of_addresses(&self, byte_count: u64) -> Option<MadeBuffer>;
    fn longest_range_of_addresses(&self) -> u64;
    /// The tiles show those of the section, or nothing, for every commit from now on.
    ///
    /// # Safety
    /// Both are this device's and not given back.
    unsafe fn map_tiles(&self, range: BufferHandle, section: Option<BufferHandle>, tiles: &[TilesMapped]) -> bool;
    /// # Safety
    /// `over` is a buffer this device made that was not given back.
    unsafe fn texture_buffer(&self, over: BufferHandle, texels: TexelsOfABuffer) -> Result<MadeTexture, NoTextureBuffer>;
    /// Resident for every commit from now on.
    ///
    /// # Safety
    /// As `texture_buffer`.
    unsafe fn make_resident(&self, buffer: BufferHandle);
    /// # Safety
    /// `allocation` is the number of a handle this device made and has not been given back,
    /// and every list that names it has run.
    unsafe fn give_back(&self, allocation: u64);
}

/// The bytes are not memory the GPU has in one piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotForTheGpu {
    /// The first byte is in no commit and no view of a section the book knows.
    InNoMemoryOfTheBook = 0,
    /// The bytes begin in memory of the book and run on where the book has none, or the
    /// whole pages around them do.
    RunsIntoNoMemory = 1,
    /// They run on into another buffer of the book's (the next commit, or a view of another
    /// section), and the device made no buffer over the run.
    RunsIntoAnotherBuffer = 2,
    /// They run on into a view of the same section whose pages do not follow, and the device
    /// made no buffer over the run.
    RunsIntoPagesThatDoNotFollow = 3,
}

impl NotForTheGpu {
    pub const ALL: [Self; 4] = [
        Self::InNoMemoryOfTheBook,
        Self::RunsIntoNoMemory,
        Self::RunsIntoAnotherBuffer,
        Self::RunsIntoPagesThatDoNotFollow,
    ];
    /// Those of bytes that begin in memory of the book, in the order of `Counts::runs_broken`.
    pub const BROKEN: [Self; 3] = [
        Self::RunsIntoNoMemory,
        Self::RunsIntoAnotherBuffer,
        Self::RunsIntoPagesThatDoNotFollow,
    ];

    pub const fn in_words(self) -> &'static str {
        match self {
            Self::InNoMemoryOfTheBook => "in no commit and no view of a section",
            Self::RunsIntoNoMemory => "running on where the book has no memory",
            Self::RunsIntoAnotherBuffer => "running on into another buffer",
            Self::RunsIntoPagesThatDoNotFollow => "running on into pages of their section that do not follow",
        }
    }
}

impl From<NotInOneBuffer> for NotForTheGpu {
    fn from(not: NotInOneBuffer) -> Self {
        match not {
            NotInOneBuffer::InNoPiece => Self::InNoMemoryOfTheBook,
            NotInOneBuffer::NotWholeInOne(at) => match at.after {
                None => Self::RunsIntoNoMemory,
                Some(after) if after.buffer != at.before.buffer => Self::RunsIntoAnotherBuffer,
                Some(_) => Self::RunsIntoPagesThatDoNotFollow,
            },
        }
    }
}

/// A piece as a report says it: its addresses, whether it is a view of a section or part of a
/// commit, and where its first byte lies in that section or in the commit's buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceSaid {
    pub bytes: BytesOfTheGame,
    pub of_a_section: bool,
    pub offset: u64,
}

/// Bytes somebody asked for that do not lie whole in one buffer: the first of a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrokenRun {
    pub asked: BytesOfTheGame,
    /// How many of them lie before the break.
    pub whole_byte_count: u64,
    pub before: PieceSaid,
    pub after: Option<PieceSaid>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoTypedView {
    NotForTheGpu(NotForTheGpu),
    NoTextureBuffer(NoTextureBuffer),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewNotKept {
    /// The book made no section of that handle, or the game has freed it.
    OfNoSection,
    /// The view has no byte, or runs past the end of its section.
    NotInsideItsSection,
}

/// A section of physical pages of the game's: a buffer of the book's.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    /// What a view of the section names it by.
    pub buffer: BufferHandle,
    /// Where the section's bytes are in this process: the game's views are mapped onto these
    /// pages.
    pub bytes: NonNull<u8>,
}

/// A piece of the game's memory with where its first byte is for the GPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceForTheGpu {
    pub bytes: BytesOfTheGame,
    pub gpu_address: GpuAddress,
}

/// What no program is to find any more: said once every list recorded before it left the
/// book has run, and before it is given back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hidden {
    /// The bytes the GPU has from `gpu_address` on: a whole buffer of the book's.
    BytesOfABuffer { gpu_address: GpuAddress, byte_count: u64 },
    /// The texture buffer of that id.
    TextureBuffer { resource_id: u64 },
}

/// Everything that is to be hidden at one moment.
#[derive(Debug)]
pub struct Due {
    leaving: Vec<Leaving>,
    /// The whole buffers, by the address the GPU has them at, rising: address and bytes.
    buffers: Vec<(u64, u64)>,
    texture_buffers: HashSet<u64>,
}

impl Due {
    pub fn is_nothing(&self) -> bool {
        self.leaving.is_empty()
    }

    /// Whether the byte the GPU has at `gpu_address` is of a buffer that is hidden.
    pub fn hides_the_byte_at(&self, gpu_address: u64) -> bool {
        let after = self.buffers.partition_point(|(begins, _)| *begins <= gpu_address);
        after
            .checked_sub(1)
            .is_some_and(|index| gpu_address - self.buffers[index].0 < self.buffers[index].1)
    }

    pub fn hides_the_texture_buffer(&self, resource_id: u64) -> bool {
        self.texture_buffers.contains(&resource_id)
    }

    #[cfg(test)]
    fn hidden(&self) -> Vec<Hidden> {
        self.leaving.iter().map(|leaving| leaving.hidden).collect()
    }
}

/// What left the book and waits to be hidden: with the numbers of the handles that are given
/// back after that, texture buffers before their buffer.
#[derive(Debug)]
struct Leaving {
    hidden: Hidden,
    allocations: Vec<u64>,
}

impl Leaving {
    fn of_a_typed_view(view: MadeTexture) -> Self {
        Self {
            hidden: Hidden::TextureBuffer {
                resource_id: view.resource_id,
            },
            allocations: vec![view.texture.0],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Buffers made over parts of commits, and their bytes.
    pub buffers_over_commits: u64,
    pub bytes_of_buffers_over_commits: u64,
    /// Parts of commits no buffer was made over, by `NoBufferOverPages::ALL`.
    pub commits_without_a_buffer: [u64; NoBufferOverPages::ALL.len()],
    pub sections_made: u64,
    pub sections_the_device_gave_none_for: u64,
    pub sections_freed: u64,
    /// A free of a section the book does not hold.
    pub frees_of_no_section: u64,
    pub views_kept: u64,
    /// Views mapped where the same pages of the same section stood already: nothing changes.
    pub views_as_they_stood: u64,
    /// By `ViewNotKept`: of no section, not inside its section.
    pub views_not_kept: [u64; 2],
    pub buffers_made_resident: u64,
    pub bytes_made_resident: u64,
    pub typed_views_made: u64,
    /// Typed views that left because no record showed them.
    pub typed_views_shown_by_none: u64,
    pub given_back: u64,
    /// Bytes asked for that begin in memory of the book and no buffer of a commit or a
    /// section holds whole, by `NotForTheGpu::BROKEN`, and the first of each.
    pub runs_broken: [u64; 3],
    pub first_broken: [Option<BrokenRun>; 3],
    /// Bytes given as far as memory stands (`for_the_gpu_as_far_as_memory_stands`).
    pub cut_where_memory_ends: u64,
    pub buffers_over_runs: u64,
    pub ranges: u64,
    pub bytes_of_ranges: u64,
    /// Parts of reservations the device gave no range for.
    pub ranges_refused: u64,
    /// Runs of tiles given to the queue: that show pages, and that show nothing.
    pub runs_of_tiles_mapped: u64,
    pub runs_of_tiles_unmapped: u64,
    /// Calls the device did not carry out.
    pub mappings_refused: u64,
    /// Runs the device made no buffer over, by `NoBufferOverPages::ALL`.
    pub runs_without_a_buffer: [u64; NoBufferOverPages::ALL.len()],
    // As they stand now.
    pub pieces: u64,
    pub buffers: u64,
    pub typed_views: u64,
    pub waiting_for_lists: u64,
}

#[derive(Debug, PartialEq, Eq)]
enum Kind {
    /// Over pages of a commit: it goes with the last of its bytes.
    OverACommit,
    /// Pages of its own, which the game maps views of: it goes when the game frees it.
    Section,
    /// Over the pages at a run of addresses, which lie in other buffers of the book too: it
    /// goes with the first of its bytes.
    OverARun,
}

/// How many typed views are made before the records are looked through again. A choice: a look
/// reads every record, and this many views are little beside those the records show.
const TYPED_VIEWS_MADE_BETWEEN_LOOKS: u64 = 4096;

#[derive(Debug)]
struct Buffer {
    gpu_address: GpuAddress,
    byte_count: u64,
    kind: Kind,
    resident: bool,
    /// The bytes of the pieces that lie in it.
    bytes_standing: u64,
    typed_views: TypedViews,
}

pub struct GamesMemory<D> {
    device: D,
    pieces: Pieces,
    runs: Runs,
    ranges: Ranges,
    buffers: HashMap<BufferHandle, Buffer>,
    /// What left the book and is still shown to programs.
    leaving: Waiting<Leaving>,
    /// The numbers of the handles of what is hidden and not yet given back.
    hidden: Waiting<u64>,
    a_section_was_freed: bool,
    looks: Looks,
    typed_views_made_by_the_last_look: u64,
    counts: Counts,
}

impl<D: Device> GamesMemory<D> {
    pub fn new(device: D) -> Self {
        Self {
            device,
            pieces: Pieces::default(),
            runs: Runs::default(),
            ranges: Ranges::default(),
            buffers: HashMap::default(),
            leaving: Waiting::default(),
            hidden: Waiting::default(),
            a_section_was_freed: false,
            looks: Looks::default(),
            typed_views_made_by_the_last_look: 0,
            counts: Counts::default(),
        }
    }

    /// The bytes standing at two addresses, and the runs of addresses with a buffer of their own.
    pub fn seen_twice(&self) -> (Vec<(Piece, Piece)>, Vec<BytesOfTheGame>) {
        (self.pieces.standing_twice(), self.runs.all().collect())
    }

    pub fn counts(&self) -> Counts {
        Counts {
            pieces: self.pieces.count() as u64,
            buffers: self.buffers.len() as u64,
            typed_views: self.buffers.values().map(|buffer| buffer.typed_views.count() as u64).sum(),
            waiting_for_lists: (self.leaving.count() + self.hidden.count()) as u64,
            ..self.counts
        }
    }

    /// The game has committed these pages. A buffer is made over every part of them that is
    /// not in the book yet; a part the device makes none over is counted and stays out.
    ///
    /// # Safety
    /// The bytes are committed memory of the game that stays so during the call.
    pub unsafe fn a_commit_stands(&mut self, bytes: BytesOfTheGame) {
        let step = step_of_a_commit();
        for part in self.pieces.not_standing_in(bytes) {
            let end = part.address + part.byte_count;
            let mut address = part.address;
            while address < end {
                let next = step.map_or(end, |step| end.min((address / step + 1) * step));
                // SAFETY: a part of what the caller promised.
                unsafe { self.a_buffer_over(BytesOfTheGame { address, byte_count: next - address }) };
                address = next;
            }
        }
    }

    /// A buffer of its own over `part`, which is in no piece.
    ///
    /// # Safety
    /// As `a_commit_stands`.
    unsafe fn a_buffer_over(&mut self, part: BytesOfTheGame) {
        {
            // SAFETY: the caller's promise.
            match unsafe { self.device.buffer_over_pages(part) } {
                Ok(made) => {
                    self.buffers.insert(
                        made.buffer,
                        Buffer {
                            gpu_address: made.gpu_address,
                            byte_count: part.byte_count,
                            kind: Kind::OverACommit,
                            resident: false,
                            bytes_standing: part.byte_count,
                            typed_views: TypedViews::default(),
                        },
                    );
                    self.pieces.stand(Piece {
                        bytes: part,
                        buffer: made.buffer,
                        offset: 0,
                    });
                    self.counts.buffers_over_commits += 1;
                    self.counts.bytes_of_buffers_over_commits += part.byte_count;
                }
                Err(why) => self.counts.commits_without_a_buffer[why as usize - 1] += 1,
            }
        }
    }

    /// The game has reserved these addresses, to map views into.
    pub fn a_reservation_stands(&mut self, bytes: BytesOfTheGame) {
        for part in self.ranges.to_be_made(bytes, self.device.longest_range_of_addresses()) {
            match self.device.range_of_addresses(part.byte_count) {
                Some(made) => {
                    self.ranges.stand(part, made);
                    self.counts.ranges += 1;
                    self.counts.bytes_of_ranges += part.byte_count;
                }
                None => self.counts.ranges_refused += 1,
            }
        }
    }

    pub fn mappings_have_changed(&self) -> bool {
        self.ranges.have_changed()
    }

    /// Every range shows, for the commits from now on, what the game has mapped by now. Commits
    /// the GPU still works on may see it too, as on the console, where the CPU maps at once and
    /// the game keeps its hands off what it still draws. Where it
    /// took pages away, a range goes on showing them until others come: the memory is the
    /// section's, so an unmap would free nothing, and Metal can carry one out after a later map
    /// of the same tile, which is then lost (`docs/todo.md`, the missing road). Only a section that is
    /// freed is unmapped, before its memory goes.
    pub fn map_what_changed(&mut self) {
        let mut tiles: HashMap<(BufferHandle, Option<BufferHandle>), Vec<TilesMapped>> = HashMap::default();
        for (range, changed) in self.ranges.take_changed() {
            let tiles_at = |bytes: BytesOfTheGame, offset: u64| TilesMapped {
                first_tile: (bytes.address - range.bytes.address) / TILE_BYTE_COUNT,
                tile_count: bytes.byte_count / TILE_BYTE_COUNT,
                first_tile_in_the_section: offset / TILE_BYTE_COUNT,
            };
            if self.a_section_was_freed {
                for gap in self.pieces.not_standing_in(changed) {
                    tiles.entry((range.buffer, None)).or_default().push(tiles_at(gap, 0));
                }
            }
            for piece in self.pieces.standing_in(changed).into_iter().filter(|piece| self.is_a_section(piece.buffer)) {
                let shown = tiles.entry((range.buffer, Some(piece.buffer))).or_default();
                shown.push(tiles_at(piece.bytes, piece.offset));
            }
        }
        self.a_section_was_freed = false;
        for ((range, section), tiles) in tiles {
            // SAFETY: a range is never given back, and a section only when the lists recorded
            // by the time its views went have run, which are committed behind this.
            if !unsafe { self.device.map_tiles(range, section, &tiles) } {
                self.counts.mappings_refused += 1;
            }
            let count = match section {
                Some(_) => &mut self.counts.runs_of_tiles_mapped,
                None => &mut self.counts.runs_of_tiles_unmapped,
            };
            *count += tiles.len() as u64;
        }
    }

    /// The game takes physical pages of that many bytes. Nothing if the device has no such
    /// buffer: those pages are then no memory of the GPU's.
    pub fn a_section_is_made(&mut self, byte_count: u64) -> Option<Section> {
        let Some(made) = self.device.section(byte_count) else {
            self.counts.sections_the_device_gave_none_for += 1;
            return None;
        };
        self.buffers.insert(
            made.handle,
            Buffer {
                gpu_address: made.address,
                byte_count,
                kind: Kind::Section,
                resident: false,
                bytes_standing: 0,
                typed_views: TypedViews::default(),
            },
        );
        self.counts.sections_made += 1;
        Some(Section {
            buffer: made.handle,
            bytes: made.bytes,
        })
    }

    /// The game has mapped `bytes` onto the pages of `section` from `offset` on. What stood
    /// at those addresses stands no more, whether the view is kept or not; where the same
    /// pages stood there already, nothing changes.
    ///
    /// # Safety
    /// As `memory_goes`.
    pub unsafe fn a_view_stands(
        &mut self,
        bytes: BytesOfTheGame,
        section: BufferHandle,
        offset: u64,
        at: Moment,
    ) -> Result<(), ViewNotKept> {
        if self.pieces.in_one_buffer(bytes) == Ok(InABuffer { buffer: section, offset }) {
            self.counts.views_as_they_stood += 1;
            return Ok(());
        }
        // SAFETY: the caller's promise.
        unsafe { self.memory_goes(bytes, at) };
        let kept = match self.buffers.get_mut(&section).filter(|buffer| buffer.kind == Kind::Section) {
            None => Err(ViewNotKept::OfNoSection),
            Some(buffer) if bytes.byte_count == 0 || offset.checked_add(bytes.byte_count).is_none_or(|end| end > buffer.byte_count) => {
                Err(ViewNotKept::NotInsideItsSection)
            }
            Some(buffer) => {
                buffer.bytes_standing += bytes.byte_count;
                if self.ranges.holding(bytes.address).is_some() {
                    Self::resident(&self.device, &mut self.counts, section, buffer);
                }
                self.pieces.stand(Piece {
                    bytes,
                    buffer: section,
                    offset,
                });
                Ok(())
            }
        };
        self.ranges.change(bytes);
        match kept {
            Ok(()) => self.counts.views_kept += 1,
            Err(why) => self.counts.views_not_kept[why as usize] += 1,
        }
        kept
    }

    /// The game takes these addresses away (a release, a decommit, an unmap), at `at`. From
    /// now on no address is given for a byte of them; what is left of a piece on either side
    /// stands on. Where the buffer was never made resident, what is left gets a buffer of its
    /// own: a buffer is not made resident over pages that are gone.
    ///
    /// # Safety
    /// What is left of a commit these bytes are taken out of is committed memory of the game
    /// that stays so during the call. And the book is told so before the pages go, or while
    /// other pages stand in their place: until then every piece is mapped memory, which a
    /// buffer over a run is made over.
    pub unsafe fn memory_goes(&mut self, bytes: BytesOfTheGame, at: Moment) {
        let taken = self.pieces.take_out(bytes);
        self.ranges.change(bytes);
        for taken in &taken {
            self.gone(taken.gone, at);
        }
        self.runs_over_go(bytes, at);
        for taken in &taken {
            let never_read = |buffer: &Buffer| buffer.kind == Kind::OverACommit && !buffer.resident;
            if self.buffers.get(&taken.gone.buffer).is_some_and(never_read) {
                let left = self.pieces.take_out_all_in(taken.gone.buffer);
                self.let_the_buffer_wait(taken.gone.buffer, at);
                for piece in left {
                    // SAFETY: the caller's promise.
                    unsafe { self.a_buffer_over(piece.bytes) };
                }
            }
        }
    }

    /// The game frees the section: every view of it goes, and the buffer.
    pub fn a_section_is_freed(&mut self, section: BufferHandle, at: Moment) {
        if self.buffers.get(&section).is_none_or(|buffer| buffer.kind != Kind::Section) {
            self.counts.frees_of_no_section += 1;
            return;
        }
        for view in self.pieces.take_out_all_in(section) {
            self.runs_over_go(view.bytes, at);
        }
        // Tiles may show its pages where the game took them away long ago.
        self.ranges.change_everywhere();
        self.a_section_was_freed = true;
        self.let_the_buffer_wait(section, at);
        self.counts.sections_freed += 1;
    }

    /// `gone`, a part of a piece, is out of the pieces. The texture buffers that show a byte
    /// of it leave; a buffer over a commit leaves with the last of its bytes.
    fn gone(&mut self, gone: Piece, at: Moment) {
        let Some(buffer) = self.buffers.get_mut(&gone.buffer) else { return };
        for view in buffer.typed_views.take_those_showing(gone.offset, gone.bytes.byte_count) {
            self.leaving.wait(at, Leaving::of_a_typed_view(view));
        }
        buffer.bytes_standing -= gone.bytes.byte_count;
        if buffer.kind == Kind::OverACommit && buffer.bytes_standing == 0 {
            self.let_the_buffer_wait(gone.buffer, at);
        }
    }

    /// Every buffer over a run that is over a byte of `bytes` leaves, whole.
    fn runs_over_go(&mut self, bytes: BytesOfTheGame, at: Moment) {
        for run in self.runs.take_out_meeting(bytes) {
            self.let_the_buffer_wait(run.buffer, at);
        }
    }

    /// The buffer is the book's no longer: no address in it is given from now on. It leaves
    /// with its texture buffers, which its bytes hide with it.
    fn let_the_buffer_wait(&mut self, handle: BufferHandle, at: Moment) {
        if let Some(mut buffer) = self.buffers.remove(&handle) {
            let mut allocations: Vec<u64> = buffer.typed_views.take_all().into_iter().map(|view| view.texture.0).collect();
            allocations.push(handle.0);
            self.leaving.wait(
                at,
                Leaving {
                    hidden: Hidden::BytesOfABuffer {
                        gpu_address: buffer.gpu_address,
                        byte_count: buffer.byte_count,
                    },
                    allocations,
                },
            );
        }
    }

    /// Whether the records are to be looked through now for the typed views they show, which
    /// the caller then does with the book not held (`the_records_show`). Said once a look.
    pub fn is_a_look_due(&mut self) -> bool {
        let is_due = self.counts.typed_views_made - self.typed_views_made_by_the_last_look >= TYPED_VIEWS_MADE_BETWEEN_LOOKS;
        if is_due {
            self.typed_views_made_by_the_last_look = self.counts.typed_views_made;
        }
        is_due
    }

    /// The records were looked through: `shown` holds the id of every typed view in one.
    /// Those in none leave, as if their bytes had gone at `at`.
    pub fn the_records_show(&mut self, shown: &HashSet<u64>, at: Moment) {
        for buffer in self.buffers.values_mut() {
            for view in buffer.typed_views.take_those_shown_by_none(shown, self.looks) {
                self.leaving.wait(at, Leaving::of_a_typed_view(view));
                self.counts.typed_views_shown_by_none += 1;
            }
        }
        self.looks.0 += 1;
    }

    /// Everything recorded up to `run` has run: what left the book by then is the caller's
    /// to hide from programs and then to say `is_hidden` of. It needs no lock of the book's
    /// for that: no address in what left is given any more.
    pub fn due_to_be_hidden(&mut self, run: Moment) -> Due {
        let leaving: Vec<Leaving> = self.leaving.free(run).collect();
        let mut buffers = Vec::new();
        let mut texture_buffers = HashSet::default();
        for leaving in &leaving {
            match leaving.hidden {
                Hidden::BytesOfABuffer { gpu_address, byte_count } => buffers.push((gpu_address.0, byte_count)),
                Hidden::TextureBuffer { resource_id } => {
                    texture_buffers.insert(resource_id);
                }
            }
        }
        buffers.sort_unstable();
        Due {
            leaving,
            buffers,
            texture_buffers,
        }
    }

    /// No program finds `due` any more, and `at` is a moment after that: it is given back
    /// once every list recorded by `at` has run.
    pub fn is_hidden(&mut self, due: Due, at: Moment) {
        for allocation in due.leaving.into_iter().flat_map(|leaving| leaving.allocations) {
            self.hidden.wait(at, allocation);
        }
    }

    /// Everything recorded up to `run` has run: what was hidden by then is given back.
    pub fn let_go_what_has_run(&mut self, run: Moment) {
        for allocation in self.hidden.free(run) {
            // SAFETY: a handle the device made for the book, taken out of the book when it
            // left, so given back once; it was hidden from programs at a moment whose lists
            // the caller says have run.
            unsafe { self.device.give_back(allocation) };
            self.counts.given_back += 1;
        }
    }

    /// The buffer is resident when this returns, and its address is given.
    fn resident(device: &D, counts: &mut Counts, handle: BufferHandle, buffer: &mut Buffer) -> GpuAddress {
        if !buffer.resident {
            // SAFETY: a buffer the book holds, so made by the device and not given back.
            unsafe { device.make_resident(handle) };
            buffer.resident = true;
            counts.buffers_made_resident += 1;
            counts.bytes_made_resident += buffer.byte_count;
        }
        buffer.gpu_address
    }

    fn said(&self, piece: Piece) -> PieceSaid {
        PieceSaid {
            bytes: piece.bytes,
            of_a_section: self.buffers.get(&piece.buffer).is_some_and(|buffer| buffer.kind == Kind::Section),
            offset: piece.offset,
        }
    }

    /// Where `bytes` lie if one buffer holds them whole: a buffer of a commit or a section,
    /// or else one over the run they are. Bytes no commit and no section holds whole are
    /// counted by what they run into, and the first of each kind is kept for the report.
    fn in_one_buffer(&mut self, bytes: BytesOfTheGame) -> Result<InABuffer, NotForTheGpu> {
        let not = match self.pieces.in_one_buffer(bytes) {
            Ok(found) => return Ok(found),
            Err(not) => not,
        };
        let why = self.counted(bytes, not);
        if why != NotForTheGpu::RunsIntoAnotherBuffer && why != NotForTheGpu::RunsIntoPagesThatDoNotFollow {
            return Err(why);
        }
        let run = self.over_the_run(bytes, why)?;
        Ok(InABuffer {
            buffer: run.buffer,
            offset: bytes.address - run.bytes.address,
        })
    }

    /// Why no commit and no section holds `bytes` whole, counted, and the first of its kind kept.
    fn counted(&mut self, bytes: BytesOfTheGame, not: NotInOneBuffer) -> NotForTheGpu {
        let why = NotForTheGpu::from(not);
        if let NotInOneBuffer::NotWholeInOne(at) = not {
            let kind = why as usize - 1;
            self.counts.runs_broken[kind] += 1;
            if self.counts.first_broken[kind].is_none() {
                self.counts.first_broken[kind] = Some(BrokenRun {
                    asked: bytes,
                    whole_byte_count: at.before.bytes.address + at.before.bytes.byte_count - bytes.address,
                    before: self.said(at.before),
                    after: at.after.map(|after| self.said(after)),
                });
            }
        }
        why
    }

    /// The buffer over a run that is over all of `bytes`: one that stands, or one made now
    /// over the whole pages around them. `broken`: why no commit and no section holds them.
    fn over_the_run(&mut self, bytes: BytesOfTheGame, broken: NotForTheGpu) -> Result<OverARun, NotForTheGpu> {
        if let Some(run) = self.runs.over(bytes) {
            return Ok(run);
        }
        let first_page = bytes.address / PAGE_BYTE_COUNT * PAGE_BYTE_COUNT;
        let pages = BytesOfTheGame {
            address: first_page,
            byte_count: (bytes.address - first_page + bytes.byte_count).next_multiple_of(PAGE_BYTE_COUNT),
        };
        if self.pieces.standing_from(pages) != pages.byte_count {
            return Err(NotForTheGpu::RunsIntoNoMemory);
        }
        // SAFETY: the pages stand, and the book is told before a piece's pages go
        // (`memory_goes`), which whoever holds the book now keeps waiting.
        let made = unsafe { self.device.buffer_over_pages(pages) }.map_err(|why| {
            self.counts.runs_without_a_buffer[why as usize - 1] += 1;
            broken
        })?;
        self.buffers.insert(
            made.buffer,
            Buffer {
                gpu_address: made.gpu_address,
                byte_count: pages.byte_count,
                kind: Kind::OverARun,
                resident: false,
                bytes_standing: pages.byte_count,
                typed_views: TypedViews::default(),
            },
        );
        let run = OverARun {
            bytes: pages,
            buffer: made.buffer,
        };
        self.runs.stand(run);
        self.counts.buffers_over_runs += 1;
        Ok(run)
    }

    /// As `for_the_gpu`, for bytes a view of the game's declares: where they run on into no
    /// memory, the bytes that stand are given, with how many they are. The game declares
    /// such a view over more than it has mapped; the GPU has what is there.
    pub fn for_the_gpu_as_far_as_memory_stands(&mut self, bytes: BytesOfTheGame) -> Result<(GpuAddress, u64), NotForTheGpu> {
        let standing = self.pieces.standing_from(bytes);
        if standing == 0 {
            return Err(NotForTheGpu::InNoMemoryOfTheBook);
        }
        let address = self.for_the_gpu(BytesOfTheGame {
            address: bytes.address,
            byte_count: standing,
        })?;
        if standing != bytes.byte_count {
            self.counts.cut_where_memory_ends += 1;
            let cut = BytesOfTheGame {
                address: bytes.address + standing - 1,
                byte_count: bytes.byte_count - standing + 1,
            };
            if let Err(not) = self.pieces.in_one_buffer(cut) {
                self.counted(bytes, not);
            }
        }
        Ok((address, standing))
    }

    /// The range of the byte at `address`: what a program finds memory in views by, which it
    /// reads on from as far as it says itself.
    /// None where a commit of the game's holds the byte: the reservation that was there is gone,
    /// and a range shows pages of sections only.
    pub fn range_at(&self, address: u64) -> Option<Range> {
        let range = self.ranges.holding(address)?;
        let is_a_page_of_a_section = |piece: Piece| self.is_a_section(piece.buffer);
        self.pieces.holding(address).is_none_or(is_a_page_of_a_section).then_some(range)
    }

    fn is_a_section(&self, buffer: BufferHandle) -> bool {
        self.buffers.get(&buffer).is_some_and(|buffer| buffer.kind == Kind::Section)
    }

    /// The range that holds `bytes`, all of which stand, and their first byte in it.
    fn in_a_range(&self, bytes: BytesOfTheGame) -> Option<(Range, u64)> {
        let range = self.range_at(bytes.address)?;
        let offset = bytes.address - range.bytes.address;
        let is_whole = bytes.byte_count != 0
            && bytes.byte_count <= range.bytes.byte_count - offset
            && self.pieces.standing_from(bytes) == bytes.byte_count;
        is_whole.then_some((range, offset))
    }

    /// As `for_the_gpu`, where the book has nothing to change for it: a commit or a section
    /// holds the bytes whole and its buffer is resident already. Nothing otherwise, which
    /// says nothing of the bytes: `for_the_gpu` does.
    pub fn where_resident_already(&self, bytes: BytesOfTheGame) -> Option<GpuAddress> {
        if let Some((range, offset)) = self.in_a_range(bytes) {
            return Some(range.gpu_address.offset_by(offset));
        }
        let found = self.pieces.in_one_buffer(bytes).ok()?;
        let buffer = self.buffers.get(&found.buffer).filter(|buffer| buffer.resident)?;
        Some(buffer.gpu_address.offset_by(found.offset))
    }

    /// As `typed_view`, where the book has nothing to change for it: the view was made before
    /// and its buffer is resident. Nothing otherwise.
    pub fn typed_view_made_already(&self, address: u64, texel_count: u64, format: ColourPixelFormat, written: bool) -> Option<u64> {
        let byte_count = texel_count.saturating_mul(format.byte_count_of_a_texel());
        let found = self.pieces.in_one_buffer(BytesOfTheGame { address, byte_count }).ok()?;
        let buffer = self.buffers.get(&found.buffer).filter(|buffer| buffer.resident)?;
        let texels = TexelsOfABuffer {
            byte_offset: found.offset,
            texel_count,
            format,
            written,
        };
        Some(buffer.typed_views.give(&texels, self.looks)?.resource_id)
    }

    /// Where the GPU has `bytes`, all of them, resident from now until the game takes them
    /// away and every list recorded before that has run.
    pub fn for_the_gpu(&mut self, bytes: BytesOfTheGame) -> Result<GpuAddress, NotForTheGpu> {
        if let Some((range, offset)) = self.in_a_range(bytes) {
            return Ok(range.gpu_address.offset_by(offset));
        }
        let found = self.in_one_buffer(bytes)?;
        let buffer = self.buffers.get_mut(&found.buffer).ok_or(NotForTheGpu::InNoMemoryOfTheBook)?;
        Ok(Self::resident(&self.device, &mut self.counts, found.buffer, buffer).offset_by(found.offset))
    }

    /// The buffer the byte at `address` lies in, where in it, and the bytes of the whole buffer.
    pub fn buffer_holding(&self, address: u64) -> Option<(BufferHandle, u64, u64)> {
        let piece = self.pieces.holding(address)?;
        let buffer = self.buffers.get(&piece.buffer)?;
        Some((piece.buffer, piece.offset + (address - piece.bytes.address), buffer.byte_count))
    }

    /// The parts of `bytes` that stand in buffers, each with its place there.
    pub fn standing_in(&self, bytes: BytesOfTheGame) -> Vec<Piece> {
        self.pieces.standing_in(bytes)
    }

    /// The buffer of the book's that holds `bytes`, all of them, and their first byte in it:
    /// what a copy of a list names them by. Resident as in `for_the_gpu`.
    pub fn buffer_bytes(&mut self, bytes: BytesOfTheGame) -> Result<BufferBytes, NotForTheGpu> {
        if let Some((range, first_byte)) = self.in_a_range(bytes) {
            return Ok(BufferBytes {
                buffer: range.buffer,
                first_byte,
            });
        }
        self.buffer_over_the_pages(bytes)
    }

    /// As `buffer_bytes`, of a buffer the processor shares and never of a range: for a texture
    /// that lies on the game's memory.
    pub fn buffer_over_the_pages(&mut self, bytes: BytesOfTheGame) -> Result<BufferBytes, NotForTheGpu> {
        let found = self.in_one_buffer(bytes)?;
        let buffer = self.buffers.get_mut(&found.buffer).ok_or(NotForTheGpu::InNoMemoryOfTheBook)?;
        Self::resident(&self.device, &mut self.counts, found.buffer, buffer);
        Ok(BufferBytes {
            buffer: found.buffer,
            first_byte: found.offset,
        })
    }

    /// The buffers of the pages that hold `bytes`, for copies out of them: part after part, all
    /// resident. Nothing where a byte stands in none.
    pub fn parts_to_copy(&mut self, bytes: BytesOfTheGame) -> Option<Vec<Piece>> {
        let parts = self.pieces.holding_all(bytes)?;
        for part in &parts {
            Self::resident(&self.device, &mut self.counts, part.buffer, self.buffers.get_mut(&part.buffer)?);
        }
        Some(parts)
    }

    /// As `parts_to_copy`, where all their buffers are resident already.
    pub fn parts_to_copy_resident_already(&self, bytes: BytesOfTheGame) -> Option<Vec<Piece>> {
        let parts = self.pieces.holding_all(bytes)?;
        let resident = |part: &Piece| self.buffers.get(&part.buffer).is_some_and(|buffer| buffer.resident);
        parts.iter().all(resident).then_some(parts)
    }

    /// As `piece_for_the_gpu`, where the piece's buffer is resident already.
    pub fn piece_resident_already(&self, address: u64) -> Option<PieceForTheGpu> {
        let piece = self.pieces.holding(address)?;
        let buffer = self.buffers.get(&piece.buffer).filter(|buffer| buffer.resident)?;
        Some(PieceForTheGpu {
            bytes: piece.bytes,
            gpu_address: buffer.gpu_address.offset_by(piece.offset),
        })
    }

    /// The piece that holds the byte at `address`, resident as in `for_the_gpu`.
    pub fn piece_for_the_gpu(&mut self, address: u64) -> Option<PieceForTheGpu> {
        let piece = self.pieces.holding(address)?;
        let buffer = self.buffers.get_mut(&piece.buffer)?;
        let gpu_address = Self::resident(&self.device, &mut self.counts, piece.buffer, buffer).offset_by(piece.offset);
        Some(PieceForTheGpu {
            bytes: piece.bytes,
            gpu_address,
        })
    }

    /// The id of the texture buffer that shows `texel_count` texels of `format` from the
    /// game's `address` on: one for the same bytes, format and use, kept until a byte it
    /// shows goes. Its buffer is resident as in `for_the_gpu`.
    pub fn typed_view(&mut self, address: u64, texel_count: u64, format: ColourPixelFormat, written: bool) -> Result<u64, NoTypedView> {
        let byte_count = texel_count.saturating_mul(format.byte_count_of_a_texel());
        let found = self
            .in_one_buffer(BytesOfTheGame { address, byte_count })
            .map_err(NoTypedView::NotForTheGpu)?;
        let not_held = NoTypedView::NotForTheGpu(NotForTheGpu::InNoMemoryOfTheBook);
        let buffer = self.buffers.get_mut(&found.buffer).ok_or(not_held)?;
        let texels = TexelsOfABuffer {
            byte_offset: found.offset,
            texel_count,
            format,
            written,
        };
        Self::resident(&self.device, &mut self.counts, found.buffer, buffer);
        if let Some(kept) = buffer.typed_views.give(&texels, self.looks) {
            return Ok(kept.resource_id);
        }
        // SAFETY: a buffer the book holds, so made by the device and not given back.
        let made = unsafe { self.device.texture_buffer(found.buffer, texels) }.map_err(NoTypedView::NoTextureBuffer)?;
        buffer.typed_views.keep(texels, made, self.looks);
        self.counts.typed_views_made += 1;
        Ok(made.resource_id)
    }
}

/// A device for tests: it makes nothing, numbers what it is asked for, and notes what is made
/// resident and given back.
#[cfg(test)]
pub mod made_up {
    use super::*;
    use graphics_layer_metal::render_pass::TextureHandle;
    use std::cell::{Cell, RefCell};

    /// The GPU address of the buffer the device made first; each later one lies this far on.
    pub const FIRST_GPU_ADDRESS: u64 = 0x7000_0000_0000;
    pub const GPU_ADDRESSES_APART: u64 = 0x100_0000_0000;
    #[derive(Debug, Default)]
    pub struct MadeUpDevice {
        pub made: Cell<u64>,
        pub refuses_buffers_over_pages: Cell<bool>,
        pub resident: RefCell<Vec<u64>>,
        pub given_back: RefCell<Vec<u64>>,
        /// What `map_tiles` was told, in order.
        pub mapped: RefCell<Vec<(BufferHandle, Option<BufferHandle>, Vec<TilesMapped>)>>,
        /// Texture buffers begin only at multiples of this; 0: anywhere.
        pub texture_buffers_begin_at_multiples_of: u64,
    }

    impl MadeUpDevice {
        fn next(&self) -> u64 {
            self.made.set(self.made.get() + 1);
            self.made.get()
        }

        /// The handle and the GPU address of the buffer made as the `number`th thing.
        pub const fn buffer(number: u64) -> (BufferHandle, GpuAddress) {
            (
                BufferHandle(number),
                GpuAddress(FIRST_GPU_ADDRESS + (number - 1) * GPU_ADDRESSES_APART),
            )
        }
    }

    impl Device for &MadeUpDevice {
        unsafe fn buffer_over_pages(&self, bytes: BytesOfTheGame) -> Result<MadeBuffer, NoBufferOverPages> {
            if bytes.byte_count == 0 || !bytes.address.is_multiple_of(PAGE_BYTE_COUNT) || !bytes.byte_count.is_multiple_of(PAGE_BYTE_COUNT)
            {
                return Err(NoBufferOverPages::NotWholePages);
            }
            if self.refuses_buffers_over_pages.get() {
                return Err(NoBufferOverPages::RefusedByTheDevice);
            }
            let (buffer, gpu_address) = MadeUpDevice::buffer(self.next());
            Ok(MadeBuffer { buffer, gpu_address })
        }

        fn range_of_addresses(&self, _: u64) -> Option<MadeBuffer> {
            let (buffer, gpu_address) = MadeUpDevice::buffer(self.next());
            Some(MadeBuffer { buffer, gpu_address })
        }

        fn longest_range_of_addresses(&self) -> u64 {
            GPU_ADDRESSES_APART
        }

        unsafe fn map_tiles(&self, range: BufferHandle, section: Option<BufferHandle>, tiles: &[TilesMapped]) -> bool {
            self.mapped.borrow_mut().push((range, section, tiles.to_vec()));
            true
        }

        fn section(&self, byte_count: u64) -> Option<SharedBuffer> {
            if byte_count == 0 {
                return None;
            }
            let (handle, address) = MadeUpDevice::buffer(self.next());
            Some(SharedBuffer {
                handle,
                address,
                bytes: NonNull::dangling(),
            })
        }

        unsafe fn texture_buffer(&self, _: BufferHandle, texels: TexelsOfABuffer) -> Result<MadeTexture, NoTextureBuffer> {
            let multiple = self.texture_buffers_begin_at_multiples_of;
            if multiple != 0 && !texels.byte_offset.is_multiple_of(multiple) {
                return Err(NoTextureBuffer::NotWhereOneCanBegin);
            }
            let number = self.next();
            Ok(MadeTexture {
                texture: TextureHandle(number),
                resource_id: 0x1d00 + number,
            })
        }

        unsafe fn make_resident(&self, buffer: BufferHandle) {
            self.resident.borrow_mut().push(buffer.0);
        }

        unsafe fn give_back(&self, allocation: u64) {
            self.given_back.borrow_mut().push(allocation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PAGE_BYTE_COUNT as PAGE;
    use super::made_up::MadeUpDevice;
    // Every `unsafe` below: the made-up device touches no memory.
    use super::*;

    /// Where the game has its commits in these tests.
    const COMMIT: u64 = 0x2_0000_0000;
    /// Where it maps views.
    const VIEWS: u64 = 0x3_0000_0000;
    const EARLY: Moment = Moment(4);
    const LATE: Moment = Moment(9);
    /// When what the lists recorded by `LATE` may read is hidden.
    const HIDDEN: Moment = Moment(12);

    /// Every list recorded up to `run` has run, and it is `now`: what is hidden from programs.
    fn hidden_when_run(memory: &mut GamesMemory<&MadeUpDevice>, run: Moment, now: Moment) -> Vec<Hidden> {
        memory.let_go_what_has_run(run);
        let due = memory.due_to_be_hidden(run);
        let hidden = due.hidden();
        memory.is_hidden(due, now);
        hidden
    }

    fn bytes(address: u64, byte_count: u64) -> BytesOfTheGame {
        BytesOfTheGame { address, byte_count }
    }

    fn committed(device: &MadeUpDevice, byte_count: u64) -> GamesMemory<&MadeUpDevice> {
        let mut memory = GamesMemory::new(device);
        // SAFETY: the made-up device touches no memory.
        unsafe { memory.a_commit_stands(bytes(COMMIT, byte_count)) };
        memory
    }

    #[test]
    fn bytes_of_a_commit_are_at_its_buffers_address_plus_their_offset_and_resident_from_the_first_asked() {
        let device = MadeUpDevice::default();
        let mut memory = committed(&device, 4 * PAGE);
        let (buffer, gpu) = MadeUpDevice::buffer(1);
        assert!(device.resident.borrow().is_empty(), "a commit nothing reads is in no residency set");
        assert_eq!(memory.for_the_gpu(bytes(COMMIT + 24, 100)), Ok(gpu.offset_by(24)));
        assert_eq!(memory.for_the_gpu(bytes(COMMIT, 4 * PAGE)), Ok(gpu));
        assert_eq!(*device.resident.borrow(), [buffer.0], "made resident once");
        assert_eq!(
            memory.for_the_gpu(bytes(COMMIT + 4 * PAGE - 4, 8)),
            Err(NotForTheGpu::RunsIntoNoMemory)
        );
        assert_eq!(memory.for_the_gpu(bytes(COMMIT - 8, 8)), Err(NotForTheGpu::InNoMemoryOfTheBook));
        let counts = memory.counts();
        assert_eq!((counts.buffers_made_resident, counts.bytes_made_resident), (1, 4 * PAGE));
    }

    #[test]
    fn a_commit_that_is_not_whole_pages_has_no_buffer_and_is_counted() {
        let device = MadeUpDevice::default();
        let mut memory = committed(&device, PAGE + 8);
        assert_eq!(memory.for_the_gpu(bytes(COMMIT, 8)), Err(NotForTheGpu::InNoMemoryOfTheBook));
        assert_eq!(memory.counts().commits_without_a_buffer, [1, 0, 0, 0]);
        assert_eq!(memory.counts().buffers, 0);
    }

    #[test]
    fn a_commit_over_one_that_stands_makes_a_buffer_only_over_what_is_new() {
        let device = MadeUpDevice::default();
        let mut memory = committed(&device, 2 * PAGE);
        // SAFETY: the made-up device touches no memory.
        unsafe { memory.a_commit_stands(bytes(COMMIT + PAGE, 3 * PAGE)) };
        assert_eq!(memory.counts().buffers_over_commits, 2);
        assert_eq!(memory.counts().bytes_of_buffers_over_commits, 4 * PAGE);
        let (_, second) = MadeUpDevice::buffer(2);
        assert_eq!(memory.for_the_gpu(bytes(COMMIT + 2 * PAGE, 2 * PAGE)), Ok(second));
        // The old and the new lie in two buffers: a third is made over the run, once.
        let (over_the_run, run) = MadeUpDevice::buffer(3);
        assert_eq!(memory.for_the_gpu(bytes(COMMIT + PAGE, 2 * PAGE)), Ok(run));
        assert_eq!(memory.for_the_gpu(bytes(COMMIT + PAGE + 8, PAGE)), Ok(run.offset_by(8)));
        assert_eq!(*device.resident.borrow(), [2, over_the_run.0]);
        assert_eq!((memory.counts().buffers_over_runs, memory.counts().buffers), (1, 3));
        assert_eq!(memory.counts().runs_broken, [0, 2, 0]);
        assert_eq!(
            memory.counts().first_broken[1],
            Some(BrokenRun {
                asked: bytes(COMMIT + PAGE, 2 * PAGE),
                whole_byte_count: PAGE,
                before: PieceSaid {
                    bytes: bytes(COMMIT, 2 * PAGE),
                    of_a_section: false,
                    offset: 0
                },
                after: Some(PieceSaid {
                    bytes: bytes(COMMIT + 2 * PAGE, 2 * PAGE),
                    of_a_section: false,
                    offset: 0
                }),
            })
        );
    }

    #[test]
    fn bytes_that_run_on_into_no_memory_are_given_as_far_as_memory_stands_and_counted() {
        let device = MadeUpDevice::default();
        let mut memory = committed(&device, 2 * PAGE);
        let (_, gpu) = MadeUpDevice::buffer(1);
        assert_eq!(
            memory.for_the_gpu_as_far_as_memory_stands(bytes(COMMIT + PAGE, 4 * PAGE)),
            Ok((gpu.offset_by(PAGE), PAGE))
        );
        assert_eq!(
            memory.for_the_gpu_as_far_as_memory_stands(bytes(COMMIT + 8, 16)),
            Ok((gpu.offset_by(8), 16))
        );
        assert_eq!(
            memory.for_the_gpu_as_far_as_memory_stands(bytes(COMMIT - 8, 16)),
            Err(NotForTheGpu::InNoMemoryOfTheBook)
        );
        let counts = memory.counts();
        assert_eq!((counts.cut_where_memory_ends, counts.runs_broken), (1, [1, 0, 0]));
        assert_eq!(counts.first_broken[0].map(|first| first.whole_byte_count), Some(PAGE));
        // Through another buffer the bytes stand on: cut only where the second ends.
        // SAFETY: the made-up device touches no memory.
        unsafe { memory.a_commit_stands(bytes(COMMIT + 2 * PAGE, PAGE)) };
        let (_, run) = MadeUpDevice::buffer(3);
        assert_eq!(
            memory.for_the_gpu_as_far_as_memory_stands(bytes(COMMIT + PAGE, 4 * PAGE)),
            Ok((run, 2 * PAGE))
        );
        assert_eq!(memory.counts().runs_broken, [2, 1, 0]);
    }

    #[test]
    fn a_buffer_over_a_run_is_over_the_whole_pages_around_the_bytes_and_goes_whole_with_the_first_byte_under_it() {
        let device = MadeUpDevice::default();
        let mut memory = GamesMemory::new(&device);
        let section = memory.a_section_is_made(16 * PAGE).expect("a section").buffer;
        // Four views side by side whose pages lie in the section in another order.
        for (view, offset) in [(0, 3 * PAGE), (1, 0), (2, 9 * PAGE), (3, PAGE)] {
            let _ = unsafe { memory.a_view_stands(bytes(VIEWS + view * PAGE, PAGE), section, offset, EARLY) };
        }
        let (over_the_run, run) = MadeUpDevice::buffer(2);
        let asked = bytes(VIEWS + PAGE - 8, PAGE + 16);
        assert_eq!(memory.for_the_gpu(asked), Ok(run.offset_by(PAGE - 8)));
        assert_eq!(
            memory.buffer_bytes(asked),
            Ok(BufferBytes {
                buffer: over_the_run,
                first_byte: PAGE - 8
            })
        );
        let words = memory
            .typed_view(asked.address, 4, ColourPixelFormat::R32Uint, false)
            .expect("a view of words");
        assert_eq!(
            memory.typed_view_made_already(asked.address, 4, ColourPixelFormat::R32Uint, false),
            None,
            "bytes over a run are answered by the book held alone"
        );
        // Bytes whole in one view are still the section's.
        let (_, of_the_section) = MadeUpDevice::buffer(1);
        assert_eq!(memory.for_the_gpu(bytes(VIEWS + 3 * PAGE, 8)), Ok(of_the_section.offset_by(PAGE)));
        assert_eq!(memory.counts().buffers_over_runs, 1);

        // A page under the run is mapped anew: the run leaves whole. Of the section, which
        // stays, nothing is hidden.
        assert_eq!(
            unsafe { memory.a_view_stands(bytes(VIEWS + 2 * PAGE, PAGE), section, 4 * PAGE, LATE) },
            Ok(())
        );
        assert_eq!(
            hidden_when_run(&mut memory, EARLY, EARLY),
            [],
            "lists recorded before it went may read it"
        );
        assert_eq!(
            hidden_when_run(&mut memory, LATE, HIDDEN),
            [Hidden::BytesOfABuffer {
                gpu_address: run,
                byte_count: 3 * PAGE
            }]
        );
        assert!(
            device.given_back.borrow().is_empty(),
            "a list recorded before the hiding may read the slot"
        );
        memory.let_go_what_has_run(HIDDEN);
        assert_eq!(
            *device.given_back.borrow(),
            [words - 0x1d00, over_the_run.0],
            "the texture buffer before its buffer"
        );
        // Asked again, a new one is made over the pages that stand there now.
        let (_, new) = MadeUpDevice::buffer(4);
        assert_eq!(memory.for_the_gpu(asked), Ok(new.offset_by(PAGE - 8)));
    }

    #[test]
    fn nothing_is_hidden_from_programs_while_a_list_recorded_before_the_memory_went_has_not_run() {
        let device = MadeUpDevice::default();
        let mut memory = GamesMemory::new(&device);
        let section = memory.a_section_is_made(16 * PAGE).expect("a section").buffer;
        let _ = unsafe { memory.a_view_stands(bytes(VIEWS, PAGE), section, 0, EARLY) };
        assert!(memory.for_the_gpu(bytes(VIEWS, 64)).is_ok());
        let words = memory
            .typed_view(VIEWS, 4, ColourPixelFormat::R32Uint, false)
            .expect("a view of words");
        // The game maps other pages there while a list that reads the first is recorded.
        let _ = unsafe { memory.a_view_stands(bytes(VIEWS, PAGE), section, 4 * PAGE, LATE) };
        assert_eq!(hidden_when_run(&mut memory, EARLY, EARLY), [], "the list has not run");
        // The section stays, so its bytes are never hidden; the texture buffer goes, and is
        // hidden by itself before it does.
        assert_eq!(
            hidden_when_run(&mut memory, LATE, HIDDEN),
            [Hidden::TextureBuffer { resource_id: words }]
        );
        assert_eq!(hidden_when_run(&mut memory, LATE, HIDDEN), [], "hidden once");
        assert!(
            device.given_back.borrow().is_empty(),
            "a list recorded before the hiding may read the slot"
        );
        memory.let_go_what_has_run(HIDDEN);
        assert_eq!(*device.given_back.borrow(), [words - 0x1d00]);
    }

    #[test]
    fn a_view_mapped_where_the_same_pages_stand_already_changes_nothing() {
        let device = MadeUpDevice::default();
        let mut memory = GamesMemory::new(&device);
        let section = memory.a_section_is_made(16 * PAGE).expect("a section").buffer;
        for (view, offset) in [(0, 3 * PAGE), (1, 0)] {
            let _ = unsafe { memory.a_view_stands(bytes(VIEWS + view * PAGE, PAGE), section, offset, EARLY) };
        }
        let over_the_run = memory.for_the_gpu(bytes(VIEWS + PAGE - 8, 16));
        assert_eq!(unsafe { memory.a_view_stands(bytes(VIEWS + PAGE, PAGE), section, 0, LATE) }, Ok(()));
        assert_eq!(hidden_when_run(&mut memory, LATE, HIDDEN), []);
        assert_eq!(
            memory.for_the_gpu(bytes(VIEWS + PAGE - 8, 16)),
            over_the_run,
            "the buffer over the run stands"
        );
        assert_eq!((memory.counts().views_kept, memory.counts().views_as_they_stood), (2, 1));
    }

    #[test]
    fn no_buffer_is_made_over_a_run_whose_pages_do_not_all_stand_or_that_the_device_refuses() {
        let device = MadeUpDevice::default();
        let mut memory = GamesMemory::new(&device);
        let section = memory.a_section_is_made(16 * PAGE).expect("a section").buffer;
        // Two views that do not follow in the section; the second ends in the middle of a page of the Mac.
        let _ = unsafe { memory.a_view_stands(bytes(VIEWS, PAGE), section, 2 * PAGE, EARLY) };
        let _ = unsafe { memory.a_view_stands(bytes(VIEWS + PAGE, PAGE / 2), section, 0, EARLY) };
        assert_eq!(memory.for_the_gpu(bytes(VIEWS + PAGE - 8, 16)), Err(NotForTheGpu::RunsIntoNoMemory));
        assert_eq!(memory.counts().runs_broken, [0, 0, 1]);
        assert_eq!(memory.counts().buffers_over_runs, 0);
        assert_eq!(device.made.get(), 1, "the device is not asked");

        let _ = unsafe { memory.a_view_stands(bytes(VIEWS + PAGE, PAGE), section, 0, EARLY) };
        device.refuses_buffers_over_pages.set(true);
        assert_eq!(
            memory.for_the_gpu(bytes(VIEWS + PAGE - 8, 16)),
            Err(NotForTheGpu::RunsIntoPagesThatDoNotFollow)
        );
        assert_eq!(memory.counts().runs_without_a_buffer, [0, 0, 1, 0]);
    }

    #[test]
    fn a_buffer_over_a_commit_goes_with_the_last_of_its_bytes_once_the_lists_recorded_by_then_have_run() {
        let device = MadeUpDevice::default();
        let mut memory = committed(&device, 4 * PAGE);
        let (buffer, gpu) = MadeUpDevice::buffer(1);
        // A list has read it: the buffer is resident.
        assert_eq!(memory.for_the_gpu(bytes(COMMIT, 8)), Ok(gpu));
        // A decommit of the middle: the rest stands on in the same buffer.
        unsafe { memory.memory_goes(bytes(COMMIT + PAGE, PAGE), EARLY) };
        assert_eq!(memory.for_the_gpu(bytes(COMMIT + PAGE, 1)), Err(NotForTheGpu::InNoMemoryOfTheBook));
        assert_eq!(memory.for_the_gpu(bytes(COMMIT + 2 * PAGE, 2 * PAGE)), Ok(gpu.offset_by(2 * PAGE)));
        assert_eq!(
            hidden_when_run(&mut memory, LATE, LATE),
            [],
            "the buffer stands: nothing of it is hidden"
        );
        // The release of the whole.
        unsafe { memory.memory_goes(bytes(COMMIT, 4 * PAGE), LATE) };
        assert_eq!(memory.for_the_gpu(bytes(COMMIT, 1)), Err(NotForTheGpu::InNoMemoryOfTheBook));
        assert_eq!(
            hidden_when_run(&mut memory, EARLY, EARLY),
            [],
            "a list recorded before the release may read it"
        );
        assert_eq!(
            hidden_when_run(&mut memory, LATE, HIDDEN),
            [Hidden::BytesOfABuffer {
                gpu_address: gpu,
                byte_count: 4 * PAGE
            }]
        );
        memory.let_go_what_has_run(LATE);
        assert!(
            device.given_back.borrow().is_empty(),
            "a list recorded before the hiding may have read the slot"
        );
        memory.let_go_what_has_run(HIDDEN);
        assert_eq!(*device.given_back.borrow(), [buffer.0]);
        assert_eq!(hidden_when_run(&mut memory, HIDDEN, HIDDEN), []);
        assert_eq!(device.given_back.borrow().len(), 1, "given back once");
        assert_eq!((memory.counts().buffers, memory.counts().waiting_for_lists), (0, 0));
    }

    #[test]
    fn bytes_whole_in_a_buffer_that_is_resident_are_found_without_a_change_to_the_book() {
        let device = MadeUpDevice::default();
        let mut memory = committed(&device, 2 * PAGE);
        assert_eq!(memory.where_resident_already(bytes(COMMIT + 8, 16)), None, "not resident yet");
        let address = memory.for_the_gpu(bytes(COMMIT + 8, 16)).expect("resident now");
        assert_eq!(memory.where_resident_already(bytes(COMMIT + 8, 16)), Some(address));
        assert_eq!(
            memory.where_resident_already(bytes(COMMIT + 2 * PAGE - 8, 16)),
            None,
            "not whole in it"
        );
        unsafe { memory.memory_goes(bytes(COMMIT, PAGE), EARLY) };
        assert_eq!(memory.where_resident_already(bytes(COMMIT + 8, 16)), None);
    }

    #[test]
    fn what_is_due_says_of_an_address_and_of_a_texture_buffer_whether_it_is_hidden() {
        let device = MadeUpDevice::default();
        let mut memory = committed(&device, 2 * PAGE);
        let gpu = memory.for_the_gpu(bytes(COMMIT, 8)).expect("resident");
        let words = memory
            .typed_view(COMMIT + 64, 16, ColourPixelFormat::R32Uint, false)
            .expect("a view of words");
        unsafe { memory.memory_goes(bytes(COMMIT, PAGE), EARLY) };
        let due = memory.due_to_be_hidden(EARLY);
        assert!(due.hides_the_texture_buffer(words) && !due.hides_the_texture_buffer(words + 1));
        assert!(!due.hides_the_byte_at(gpu.0), "the buffer stands");
        memory.is_hidden(due, LATE);
        unsafe { memory.memory_goes(bytes(COMMIT + PAGE, PAGE), LATE) };
        assert!(memory.due_to_be_hidden(EARLY).is_nothing());
        let due = memory.due_to_be_hidden(LATE);
        assert_eq!(
            [gpu.0 - 1, gpu.0, gpu.0 + 2 * PAGE - 1, gpu.0 + 2 * PAGE, 0].map(|address| due.hides_the_byte_at(address)),
            [false, true, true, false, false]
        );
    }

    #[test]
    fn memory_committed_again_where_some_went_has_a_buffer_of_its_own_over_the_new_pages() {
        let device = MadeUpDevice::default();
        let mut memory = committed(&device, 2 * PAGE);
        assert!(memory.for_the_gpu(bytes(COMMIT + PAGE, 8)).is_ok());
        unsafe { memory.memory_goes(bytes(COMMIT, PAGE), EARLY) };
        // SAFETY: the made-up device touches no memory.
        unsafe { memory.a_commit_stands(bytes(COMMIT, PAGE)) };
        let (_, new) = MadeUpDevice::buffer(2);
        assert_eq!(memory.for_the_gpu(bytes(COMMIT, PAGE)), Ok(new));
        let (_, over_the_run) = MadeUpDevice::buffer(3);
        assert_eq!(memory.for_the_gpu(bytes(COMMIT, 2 * PAGE)), Ok(over_the_run));
    }

    #[test]
    fn views_of_a_section_are_where_the_section_has_their_pages() {
        let device = MadeUpDevice::default();
        let mut memory = GamesMemory::new(&device);
        let section = memory.a_section_is_made(16 * PAGE).expect("a section");
        let (buffer, gpu) = MadeUpDevice::buffer(1);
        assert_eq!(section.buffer, buffer);
        assert!(
            device.resident.borrow().is_empty(),
            "a section nothing reads is in no residency set"
        );
        for (view, offset) in [(0, 4 * PAGE), (1, 5 * PAGE), (2, 9 * PAGE)] {
            assert_eq!(
                unsafe { memory.a_view_stands(bytes(VIEWS + view * PAGE, PAGE), buffer, offset, EARLY) },
                Ok(())
            );
        }
        // The same pages at a second address.
        assert_eq!(
            unsafe { memory.a_view_stands(bytes(VIEWS + 8 * PAGE, PAGE), buffer, 4 * PAGE, EARLY) },
            Ok(())
        );
        assert_eq!(memory.for_the_gpu(bytes(VIEWS + 8, 2 * PAGE - 8)), Ok(gpu.offset_by(4 * PAGE + 8)));
        assert_eq!(memory.for_the_gpu(bytes(VIEWS + 8 * PAGE + 8, 16)), Ok(gpu.offset_by(4 * PAGE + 8)));
        assert_eq!(
            memory.piece_for_the_gpu(VIEWS + PAGE + 4),
            Some(PieceForTheGpu {
                bytes: bytes(VIEWS + PAGE, PAGE),
                gpu_address: gpu.offset_by(5 * PAGE)
            })
        );
        assert_eq!(*device.resident.borrow(), [buffer.0], "resident from the first address given, once");
    }

    /// A tile of a range, which a made-up section has too.
    const TILE: u64 = TILE_BYTE_COUNT;

    #[test]
    fn views_in_a_reservation_are_read_through_its_range_however_their_pages_follow_each_other() {
        let device = MadeUpDevice::default();
        let mut memory = GamesMemory::new(&device);
        memory.a_reservation_stands(bytes(VIEWS, 8 * TILE));
        let (range, gpu) = MadeUpDevice::buffer(1);
        let section = memory.a_section_is_made(16 * TILE).expect("a section").buffer;
        let map = |memory: &mut GamesMemory<_>, view: u64, offset: u64| {
            assert_eq!(
                unsafe { memory.a_view_stands(bytes(VIEWS + view * TILE, TILE), section, offset * TILE, EARLY) },
                Ok(())
            );
        };
        map(&mut memory, 0, 3);
        map(&mut memory, 1, 0);
        assert_eq!(*device.resident.borrow(), [section.0], "a range shows its pages");
        assert_eq!(memory.for_the_gpu(bytes(VIEWS + 8, 2 * TILE - 8)), Ok(gpu.offset_by(8)));
        assert_eq!(memory.where_resident_already(bytes(VIEWS + TILE, 4)), Some(gpu.offset_by(TILE)));
        assert_eq!(
            memory.buffer_bytes(bytes(VIEWS + TILE - 4, 8)),
            Ok(BufferBytes {
                buffer: range,
                first_byte: TILE - 4
            })
        );
        assert_eq!(
            memory.for_the_gpu(bytes(VIEWS + TILE, 2 * TILE)),
            Err(NotForTheGpu::RunsIntoNoMemory)
        );
        assert_eq!(memory.counts().buffers_over_runs, 0);
    }

    #[test]
    fn a_commit_where_a_reservation_was_is_read_by_its_own_buffer_and_mapped_into_no_range() {
        let device = MadeUpDevice::default();
        let mut memory = GamesMemory::new(&device);
        memory.a_reservation_stands(bytes(VIEWS, 8 * TILE));
        unsafe { memory.memory_goes(bytes(VIEWS, 8 * TILE), EARLY) };
        unsafe { memory.a_commit_stands(bytes(VIEWS, 2 * TILE)) };
        let (_, commit) = MadeUpDevice::buffer(2);
        assert_eq!(memory.for_the_gpu(bytes(VIEWS + 8, 16)), Ok(commit.offset_by(8)));
        assert_eq!(memory.range_at(VIEWS), None);
        assert!(memory.range_at(VIEWS + 4 * TILE).is_some());
        memory.map_what_changed();
        assert_eq!(*device.mapped.borrow(), []);
    }

    #[test]
    fn the_queue_is_told_what_stands_at_its_next_commit_and_only_where_something_changed() {
        let device = MadeUpDevice::default();
        let mut memory = GamesMemory::new(&device);
        memory.a_reservation_stands(bytes(VIEWS, 8 * TILE));
        memory.a_reservation_stands(bytes(VIEWS, 8 * TILE));
        let (range, _) = MadeUpDevice::buffer(1);
        let section = memory.a_section_is_made(16 * TILE).expect("a section").buffer;
        let tiles = |first_tile, tile_count, first_tile_in_the_section| TilesMapped {
            first_tile,
            tile_count,
            first_tile_in_the_section,
        };
        unsafe {
            memory
                .a_view_stands(bytes(VIEWS + TILE, 2 * TILE), section, 5 * TILE, EARLY)
                .unwrap();
            memory
                .a_view_stands(bytes(VIEWS + 2 * TILE, TILE), section, 9 * TILE, EARLY)
                .unwrap();
        }
        assert!(memory.mappings_have_changed());
        memory.map_what_changed();
        assert_eq!(
            *device.mapped.borrow(),
            [(range, Some(section), vec![tiles(1, 1, 5), tiles(2, 1, 9)])]
        );
        device.mapped.borrow_mut().clear();
        assert!(!memory.mappings_have_changed());
        unsafe { memory.memory_goes(bytes(VIEWS, 2 * TILE), LATE) };
        memory.map_what_changed();
        assert_eq!(*device.mapped.borrow(), [], "no unmap, which could undo a later map");
        memory.a_section_is_freed(section, LATE);
        memory.map_what_changed();
        assert_eq!(*device.mapped.borrow(), [(range, None, vec![tiles(0, 8, 0)])], "its memory goes");
        assert_eq!(memory.counts().ranges, 1, "a reservation made again finds its range");
    }

    #[test]
    fn a_view_of_no_section_or_past_its_section_is_not_kept_and_what_stood_there_is_gone_all_the_same() {
        let device = MadeUpDevice::default();
        let mut memory = GamesMemory::new(&device);
        let section = memory.a_section_is_made(2 * PAGE).expect("a section").buffer;
        assert_eq!(unsafe { memory.a_view_stands(bytes(VIEWS, PAGE), section, PAGE, EARLY) }, Ok(()));
        assert_eq!(
            unsafe { memory.a_view_stands(bytes(VIEWS, PAGE), BufferHandle(77), 0, EARLY) },
            Err(ViewNotKept::OfNoSection)
        );
        assert_eq!(
            unsafe { memory.a_view_stands(bytes(VIEWS, 2 * PAGE), section, PAGE, EARLY) },
            Err(ViewNotKept::NotInsideItsSection)
        );
        assert_eq!(
            unsafe { memory.a_view_stands(bytes(VIEWS, 0), section, 0, EARLY) },
            Err(ViewNotKept::NotInsideItsSection)
        );
        assert_eq!(memory.for_the_gpu(bytes(VIEWS, 1)), Err(NotForTheGpu::InNoMemoryOfTheBook));
        assert_eq!((memory.counts().views_kept, memory.counts().views_not_kept), (1, [1, 2]));
    }

    #[test]
    fn a_section_stands_without_views_and_goes_with_all_of_them_when_the_game_frees_it() {
        let device = MadeUpDevice::default();
        let mut memory = GamesMemory::new(&device);
        let section = memory.a_section_is_made(4 * PAGE).expect("a section").buffer;
        let (_, gpu) = MadeUpDevice::buffer(1);
        assert_eq!(unsafe { memory.a_view_stands(bytes(VIEWS, PAGE), section, 0, EARLY) }, Ok(()));
        unsafe { memory.memory_goes(bytes(VIEWS, PAGE), EARLY) };
        assert_eq!(
            hidden_when_run(&mut memory, LATE, LATE),
            [],
            "the unmap of its last view frees no section"
        );
        assert_eq!(
            unsafe { memory.a_view_stands(bytes(VIEWS, 2 * PAGE), section, 2 * PAGE, LATE) },
            Ok(())
        );
        memory.a_section_is_freed(section, LATE);
        assert_eq!(memory.for_the_gpu(bytes(VIEWS, 1)), Err(NotForTheGpu::InNoMemoryOfTheBook));
        memory.a_section_is_freed(section, LATE);
        assert_eq!((memory.counts().sections_freed, memory.counts().frees_of_no_section), (1, 1));
        assert_eq!(
            hidden_when_run(&mut memory, LATE, HIDDEN),
            [Hidden::BytesOfABuffer {
                gpu_address: gpu,
                byte_count: 4 * PAGE
            }]
        );
        memory.let_go_what_has_run(HIDDEN);
        assert_eq!(*device.given_back.borrow(), [section.0]);
    }

    #[test]
    fn a_commit_is_not_freed_as_a_section() {
        let device = MadeUpDevice::default();
        let mut memory = committed(&device, PAGE);
        let (buffer, _) = MadeUpDevice::buffer(1);
        memory.a_section_is_freed(buffer, EARLY);
        assert_eq!(
            unsafe { memory.a_view_stands(bytes(VIEWS, PAGE), buffer, 0, EARLY) },
            Err(ViewNotKept::OfNoSection)
        );
        assert!(memory.for_the_gpu(bytes(COMMIT, PAGE)).is_ok());
    }

    #[test]
    fn one_typed_view_is_kept_for_the_same_bytes_and_goes_before_its_buffer_when_a_byte_it_shows_goes() {
        let device = MadeUpDevice::default();
        let mut memory = committed(&device, 2 * PAGE);
        let (buffer, _) = MadeUpDevice::buffer(1);
        let words = memory
            .typed_view(COMMIT + 64, 16, ColourPixelFormat::R32Uint, false)
            .expect("a view of words");
        assert_ne!(words, 0);
        assert_eq!(memory.typed_view(COMMIT + 64, 16, ColourPixelFormat::R32Uint, false), Ok(words));
        assert_eq!(
            memory.typed_view_made_already(COMMIT + 64, 16, ColourPixelFormat::R32Uint, false),
            Some(words)
        );
        assert_eq!(
            memory.typed_view_made_already(COMMIT + 64, 16, ColourPixelFormat::R32Uint, true),
            None
        );
        let in_the_second_page = memory
            .typed_view(COMMIT + PAGE, 4, ColourPixelFormat::Rgba8Unorm, false)
            .expect("a view of bytes");
        assert_ne!(in_the_second_page, words);
        assert_eq!(*device.resident.borrow(), [buffer.0], "what a typed view shows is resident");
        assert_eq!(memory.counts().typed_views, 2);
        assert_eq!(
            memory.typed_view(COMMIT + 2 * PAGE - 8, 4, ColourPixelFormat::R32Uint, false),
            Err(NoTypedView::NotForTheGpu(NotForTheGpu::RunsIntoNoMemory))
        );

        unsafe { memory.memory_goes(bytes(COMMIT, PAGE), EARLY) };
        assert_eq!(memory.counts().typed_views, 1, "the view in the page that stands is kept");
        assert_eq!(
            hidden_when_run(&mut memory, EARLY, EARLY),
            [Hidden::TextureBuffer { resource_id: words }]
        );
        memory.let_go_what_has_run(EARLY);
        // The device numbered the first view 2: the buffer was 1.
        assert_eq!(*device.given_back.borrow(), [2]);
        unsafe { memory.memory_goes(bytes(COMMIT + PAGE, PAGE), LATE) };
        assert_eq!(
            hidden_when_run(&mut memory, LATE, HIDDEN).len(),
            2,
            "the texture buffer in the page that went, and the buffer"
        );
        memory.let_go_what_has_run(HIDDEN);
        assert_eq!(
            *device.given_back.borrow(),
            [2, 3, buffer.0],
            "a texture buffer goes before the buffer it shows"
        );
    }

    #[test]
    fn a_typed_view_the_device_refuses_is_refused_with_the_devices_word() {
        let device = MadeUpDevice {
            texture_buffers_begin_at_multiples_of: 16,
            ..Default::default()
        };
        let mut memory = committed(&device, PAGE);
        assert_eq!(
            memory.typed_view(COMMIT + 4, 1, ColourPixelFormat::R32Uint, false),
            Err(NoTypedView::NoTextureBuffer(NoTextureBuffer::NotWhereOneCanBegin))
        );
        assert_eq!(memory.counts().typed_views, 0);
    }

    #[test]
    fn what_is_left_of_a_commit_nothing_read_gets_buffers_of_its_own_when_a_part_goes() {
        let device = MadeUpDevice::default();
        let mut memory = committed(&device, 4 * PAGE);
        let (whole, _) = MadeUpDevice::buffer(1);
        unsafe { memory.memory_goes(bytes(COMMIT + PAGE, PAGE), EARLY) };
        // No buffer is made resident over pages that are gone: the first goes, never read.
        hidden_when_run(&mut memory, EARLY, EARLY);
        memory.let_go_what_has_run(EARLY);
        assert_eq!(*device.given_back.borrow(), [whole.0]);
        let (_, before) = MadeUpDevice::buffer(2);
        let (_, behind) = MadeUpDevice::buffer(3);
        assert_eq!(memory.for_the_gpu(bytes(COMMIT, PAGE)), Ok(before));
        assert_eq!(memory.for_the_gpu(bytes(COMMIT + 2 * PAGE, 2 * PAGE)), Ok(behind));
        assert_eq!(memory.counts().buffers, 2);
    }
}
