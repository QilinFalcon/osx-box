//! The frame book: what the layer commits to the GPU, frame by frame. It describes the game
//! and the layer, never a comparison.
//!
//! - **Where it hears.** At the one place every piece of the layer's work is committed
//!   (`platform::metal_queue`), in the order of the commit, and where a frame is shown.
//!   Nothing of the game is read: the counts of a piece are the ones its recorder made as
//!   it wrote the list (`graphics_layer_metal::counted`), so the sums cost an addition a piece.
//! - **Always:** the sums of the frame shown last and of the whole run (`report`), with the
//!   time the book itself took, so its cost is seen and not guessed.
//! - **One whole frame as a file**, where the environment names one in `GRAPHICS_LAYER_FRAME_BOOK`:
//!   whenever no file is there at the end of a frame, the next frame is written to it
//!   (`written`). Delete the file to have another frame. Without the name nothing is kept.
//!
//! - **What was left out, by name.** Every part of the layer counts by name what it refuses
//!   or leaves to the game (the rows of the run's report, the refusals in capitals). A whole
//!   frame ends with the rows that changed between its two ends, the ones in capitals first.
//!   Those counts are made where a list is recorded and the frame is cut where lists are
//!   committed, so a row can belong to the frame before or after by a little.
//!
//! - **Time on the GPU, for a whole frame only.** The commits of a frame being written down
//!   are committed timed: the GPU notes its clock in front of each piece and behind it
//!   (Metal 4's heap of timestamps, `metal4_work.h`). The file is written once the GPU has
//!   run them, some frames later. A piece has an interval; pieces overlap on this GPU, so
//!   the frame's busy time is the intervals laid over one another, not their sum. While no
//!   frame is written down no heap is made and nothing is written.
//!
//! - **A row for every frame** in a file beside it: when it came and what it cost (`every_frame`).
//!
//! - **Pictures, on request.** What the targets of passes hold, as numbers and as files of
//!   floats, for one whole frame or for some places over many frames (`pictures`).
//!
//! - **What a draw or a dispatch reads, on request** (`inputs`), and through the whole run
//!   the views of two marks (`marked`).
//!
//! NOT IN THE BOOK: the vertex and the fragment work of a pass apart (the clock is read
//! around a piece, not inside its encoder).
pub mod described;
pub mod every_frame;
pub mod exr;
pub mod inputs;
pub mod marked;
pub mod pictures;
pub mod pictures_of_the_run;
pub mod texels;
pub mod trial;
pub mod values;
pub mod uses;
pub mod written;

use crate::report::{StageReport, count_name_kept_once};
use described::{Counts, Kind, Piece, piece_of};
use graphics_layer_metal::native_library::{TimesOfACommit, Work};
use graphics_layer_metal::render_pass::TextureHandle;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// The environment's name for the file of a whole frame.
pub const FILE_OF_A_FRAME: &str = "GRAPHICS_LAYER_FRAME_BOOK";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sums {
    pub render_passes: u64,
    pub compute_pieces: u64,
    pub upscales: u64,
    pub words: u64,
    pub bytes_carried: u64,
    pub lists_not_read_back: u64,
    pub counts: Counts,
}

impl Sums {
    fn add_a_piece(&mut self, piece: &Piece) {
        match piece.kind {
            Kind::Pass => self.render_passes += 1,
            Kind::Compute => self.compute_pieces += 1,
            Kind::Upscale => self.upscales += 1,
        }
        self.words += piece.word_count;
        self.bytes_carried += piece.upload_byte_count;
        self.lists_not_read_back += u64::from(piece.not_read);
        self.counts.add(&piece.counts);
    }

    fn rows(&self) -> Vec<(&'static str, u64)> {
        let own = [
            ("render passes", self.render_passes),
            ("compute pieces", self.compute_pieces),
            ("upscales", self.upscales),
            ("words", self.words),
            ("bytes carried", self.bytes_carried),
            ("LISTS NOT READ BACK", self.lists_not_read_back),
            ("targets cleared", self.counts.targets_cleared),
        ];
        own.into_iter()
            .chain(Counts::NAMES.into_iter().zip(self.counts.as_numbers()))
            .collect()
    }
}

/// What the book asks of the layer for a whole frame, and only then.
#[derive(Clone, Copy)]
pub struct TheLayerSays {
    /// What every part of the layer has counted so far, by name.
    pub counted: fn() -> Vec<StageReport>,
    /// The word a recorder gave a piece, as a place in the game.
    pub place: fn(u64) -> String,
    /// The size and format of the texture a target names, asked when the frame is written:
    /// nothing where the layer's book of target textures does not hold it then.
    pub target: fn(TextureHandle) -> Option<String>,
    /// The GPU's clock around the pieces of a timed commit (`NativeLibrary::times_of_a_commit`).
    pub times: fn(commit: u64, piece_count: usize) -> TimesOfACommit,
}

impl TheLayerSays {
    pub const NOTHING: Self = Self {
        counted: Vec::new,
        place: |place| format!("{place:#x}"),
        target: |_| None,
        times: |_, _| TimesOfACommit::None,
    };
}

/// A timed commit of a whole frame: its number, its first piece among the frame's, its pieces.
struct TimedCommit {
    commit: u64,
    first_piece: usize,
    piece_count: usize,
}

#[derive(Default)]
struct WholeFrame {
    pieces: Vec<Piece>,
    /// What the layer had counted when the frame began.
    counted_before: Vec<StageReport>,
    commits: Vec<TimedCommit>,
    /// Each timed commit and its first piece, for the text.
    commits_said: String,
    /// The GPU's ticks around each piece that has them, and the ticks of a second.
    ticks: Vec<(usize, u64, u64)>,
    ticks_a_second: u64,
}

struct Waiting {
    frame: u64,
    whole: WholeFrame,
    /// The rows that grew in the frame, as text.
    counted: String,
    frames_waited: u32,
}

/// A frame whose commits the GPU has not run this many frames after it is written without
/// their times. Not measured: far more than a commit is known to take.
const MOST_FRAMES_WAITED_FOR_TIMES: u32 = 30;

#[derive(Default)]
pub struct Book {
    frames_shown: u64,
    this_frame: Sums,
    last_frame: Sums,
    run: Sums,
    time_taken: Duration,
    /// The frame being written down whole; nothing while none is.
    whole_frame: Option<WholeFrame>,
    every_frame: every_frame::EveryFrame,
    /// A whole frame that has ended and waits for the GPU to have run its commits.
    waiting: Option<Waiting>,
    frames_written: u64,
    frames_not_written: u64,
}

impl Book {
    /// The layer commits `works`. Where the commit is to be timed, since it belongs to a frame
    /// being written down whole: the place of its first piece among that frame's.
    pub fn committed(&mut self, works: &[Work]) -> Option<usize> {
        let started = Instant::now();
        let first_piece = self.whole_frame.as_ref().map(|whole| whole.pieces.len());
        for work in works {
            let piece = piece_of(work, self.whole_frame.is_some());
            self.this_frame.add_a_piece(&piece);
            self.run.add_a_piece(&piece);
            if let Some(whole) = &mut self.whole_frame {
                whole.pieces.push(piece);
            }
        }
        self.time_taken += started.elapsed();
        first_piece
    }

    /// The `piece_count` pieces from `first_piece` on, as `committed` answered, were the
    /// timed commit `commit`. Two threads commit, so other pieces may have come between.
    pub fn was_committed_as(&mut self, commit: u64, first_piece: usize, piece_count: usize) {
        // A frame shown between the two calls has taken the pieces with it: no times for them.
        if let Some(whole) = self
            .whole_frame
            .as_mut()
            .filter(|whole| whole.pieces.len() >= first_piece + piece_count)
        {
            whole.commits_said.push_str(&format!(" {commit}@{first_piece}"));
            whole.commits.push(TimedCommit {
                commit,
                first_piece,
                piece_count,
            });
        }
    }

    /// The piece `piece` of the frame being written down whole left `text` in a target.
    pub fn said_of_a_picture(&mut self, piece: usize, text: String) {
        if let Some(piece) = self.whole_frame.as_mut().and_then(|whole| whole.pieces.get_mut(piece)) {
            piece.pictures.push(text);
        }
    }

    /// A frame was shown. The text of a frame written down whole, once the GPU has run its
    /// commits (or was waited for long enough); `next_is_wanted` says whether the frame that
    /// begins is to be written down. `says` is asked only for a whole frame.
    pub fn a_frame_was_shown(&mut self, next_is_wanted: bool, says: &TheLayerSays) -> Option<String> {
        let started = Instant::now();
        self.frames_shown += 1;
        self.last_frame = std::mem::take(&mut self.this_frame);
        if let Some(whole) = self.whole_frame.take() {
            let counted = written::text_of_what_was_counted(&whole.counted_before, &(says.counted)());
            self.waiting = Some(Waiting {
                frame: self.frames_shown,
                whole,
                counted,
                frames_waited: 0,
            });
        } else if self.waiting.is_none() && next_is_wanted {
            self.whole_frame = Some(WholeFrame {
                counted_before: (says.counted)(),
                ..WholeFrame::default()
            });
        }
        let text = self.text_of_the_frame_that_waits(says);
        self.time_taken += started.elapsed();
        text
    }

    fn text_of_the_frame_that_waits(&mut self, says: &TheLayerSays) -> Option<String> {
        let waiting = self.waiting.as_mut()?;
        let give_up = waiting.frames_waited >= MOST_FRAMES_WAITED_FOR_TIMES;
        waiting.frames_waited += 1;
        let whole = &mut waiting.whole;
        let mut not_run_yet = Vec::new();
        for timed in std::mem::take(&mut whole.commits) {
            match (says.times)(timed.commit, timed.piece_count) {
                TimesOfACommit::Given { ticks, ticks_a_second } => {
                    whole.ticks_a_second = ticks_a_second;
                    let around = ticks.chunks_exact(2).enumerate();
                    whole
                        .ticks
                        .extend(around.map(|(piece, around)| (timed.first_piece + piece, around[0], around[1])));
                }
                TimesOfACommit::NotRunYet if !give_up => not_run_yet.push(timed),
                TimesOfACommit::NotRunYet | TimesOfACommit::None => {}
            }
        }
        if !not_run_yet.is_empty() {
            whole.commits = not_run_yet;
            return None;
        }
        let mut waiting = self.waiting.take()?;
        let whole = &mut waiting.whole;
        let first = whole.ticks.iter().map(|(_, began, _)| *began).min().unwrap_or(0);
        let milliseconds = |tick: u64| tick.saturating_sub(first) as f64 * 1e3 / whole.ticks_a_second.max(1) as f64;
        for (piece, began, ended) in &whole.ticks {
            if let Some(piece) = whole.pieces.get_mut(*piece) {
                piece.on_the_gpu = Some((milliseconds(*began), milliseconds(*ended)));
            }
        }
        let mut text = written::text_of(waiting.frame, &whole.pieces, says);
        text.push_str(&format!("\ncommits, each with its first piece:{}\n", waiting.whole.commits_said));
        text.push_str(&waiting.counted);
        Some(text)
    }

    pub fn report(&self) -> StageReport {
        let named = |of: &str, rows: Vec<(&'static str, u64)>| -> Vec<(&'static str, u64)> {
            rows.into_iter()
                .filter(|(_, number)| *number != 0)
                .map(|(name, number)| (count_name_kept_once(format!("{of}: {name}")), number))
                .collect()
        };
        let mut counts = vec![
            ("frames shown", self.frames_shown),
            ("whole frames written to the file", self.frames_written),
            ("WHOLE FRAMES NOT WRITTEN: the file could not be made", self.frames_not_written),
            ("microseconds the book took, all frames", self.time_taken.as_micros() as u64),
        ];
        counts.extend(named("the frame shown last", self.last_frame.rows()));
        counts.extend(named("the run", self.run.rows()));
        StageReport {
            name: "frame_book".to_string(),
            counts,
            first_difference: None,
        }
    }
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);
static FRAMES_SHOWN: AtomicU64 = AtomicU64::new(0);

fn with_the_book<Answer>(of: impl FnOnce(&mut Book) -> Answer) -> Answer {
    // Held by the thread that commits, never by one that records.
    let mut book = BOOK.lock().unwrap_or_else(PoisonError::into_inner);
    of(book.get_or_insert_with(Book::default))
}

fn file_of_a_frame() -> Option<&'static PathBuf> {
    static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();
    FILE.get_or_init(|| std::env::var_os(FILE_OF_A_FRAME).filter(|name| !name.is_empty()).map(PathBuf::from))
        .as_ref()
}

/// A place as the book says it, of the recorder's word for it.
pub fn name_of_the_place(place: u64) -> String {
    (THE_LAYER_SAYS.get().unwrap_or(&TheLayerSays::NOTHING).place)(place)
}

/// A file of its own beside the book, by its ending; nothing where no book is named.
pub fn file_beside_the_book(ending: &str) -> Option<PathBuf> {
    file_of_a_frame().map(|book| pictures::beside(book, ending))
}

/// Whether the environment names a frame book: what only a book has a use for is done only
/// then.
pub fn a_book_is_named() -> bool {
    file_of_a_frame().is_some()
}

static THE_LAYER_SAYS: OnceLock<TheLayerSays> = OnceLock::new();

/// Who answers the book at the two ends of a whole frame. None may ask the book itself.
pub fn the_layer_says(says: TheLayerSays) {
    let _ = THE_LAYER_SAYS.set(says);
}

/// The layer commits `works`, in this order. Where the commit is to be timed: the word to
/// give `was_committed_as` with the commit's number.
pub fn committed(works: &[Work]) -> Option<usize> {
    with_the_book(|book| book.committed(works))
}

/// The `piece_count` pieces `committed` answered `first_piece` for were committed as `commit`.
pub fn was_committed_as(commit: u64, first_piece: usize, piece_count: usize) {
    with_the_book(|book| book.was_committed_as(commit, first_piece, piece_count));
}

/// The layer shows a frame: everything committed since the frame before is that frame's.
pub fn a_frame_was_shown() {
    FRAMES_SHOWN.fetch_add(1, Ordering::Relaxed);
    let file = file_of_a_frame();
    // One question to the file system a frame, and only where a file was named.
    let draws = file.map_or(0, |_| with_the_book(|book| book.this_frame.counts.draws));
    let every_target_is_asked = file.is_some_and(|file| pictures_of_the_run::every_target_is_asked(file, draws));
    let next_is_wanted = every_target_is_asked || file.is_some_and(|file| !file.exists());
    let says = THE_LAYER_SAYS.get().unwrap_or(&TheLayerSays::NOTHING);
    let (text, frame, a_whole_frame_begins) = with_the_book(|book| {
        let text = book.a_frame_was_shown(next_is_wanted, says);
        (text, book.frames_shown, book.whole_frame.is_some())
    });
    pictures_of_the_run::a_frame_begins(frame, a_whole_frame_begins, draws);
    inputs::a_frame_begins(draws);
    uses::a_frame_begins(frame);
    trial::a_frame_begins(frame);
    values::a_frame_begins(trial::way());
    if let Some(file) = file {
        let rows = with_the_book(|book| book.every_frame.shown(frame, &book.last_frame, Instant::now()));
        if let Some(rows) = rows {
            every_frame::write(file, &rows);
        }
    }
    let Some(text) = text else {
        return;
    };
    let written = file.is_some_and(|file| std::fs::write(pictures_of_the_run::file_of_the_whole_frame(file), text).is_ok());
    with_the_book(|book| match written {
        true => book.frames_written += 1,
        false => book.frames_not_written += 1,
    });
}

/// The sums of the frame shown last.
pub fn last_frame() -> Sums {
    with_the_book(|book| book.last_frame)
}

/// Frames the layer has shown so far. Asked without the book, which the committing thread
/// may hold.
pub fn frames_shown() -> u64 {
    FRAMES_SHOWN.load(Ordering::Relaxed)
}

pub fn report() -> Option<StageReport> {
    let mut report = with_the_book(|book| book.report());
    report.counts.extend(pictures_of_the_run::rows());
    report.counts.extend(inputs::rows());
    report.counts.extend(marked::rows());
    Some(report)
}

#[cfg(test)]
mod tests;
