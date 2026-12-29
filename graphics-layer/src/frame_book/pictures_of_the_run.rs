//! The pictures of this run (`super::pictures`): where the request is read once a frame, and
//! where the lines and the files of what was copied are written. The queue asks here what to
//! copy around the pieces it commits, and hands the bytes back.
use super::pictures::{
    AroundAPiece, CopyOfATarget, Line, Pictures, Said, book_of_a_frame_with_pictures, file_of_a_request, file_of_what_is_watched,
    folder_of_pictures, wanted_of,
};
use crate::report::count_name_kept_once;
use crate::target_textures::SeenByAHandle;
use graphics_layer_metal::native_library::Work;
use graphics_layer_metal::render_pass::TextureHandle;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};

/// Whether anything is copied now: all a commit asks while nothing is.
static ON: AtomicBool = AtomicBool::new(false);
static PICTURES: LazyLock<Mutex<Pictures>> = LazyLock::new(Mutex::default);
static SEEN: OnceLock<fn(TextureHandle) -> Option<SeenByAHandle>> = OnceLock::new();
static NOT_WRITTEN: AtomicU64 = AtomicU64::new(0);

fn pictures() -> MutexGuard<'static, Pictures> {
    // Held by the thread that commits; every call leaves the maps whole.
    PICTURES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Who says what a handle of a list shows: the book of the textures the GPU writes.
pub fn the_textures_are_seen_by(seen: fn(TextureHandle) -> Option<SeenByAHandle>) {
    let _ = SEEN.set(seen);
}

fn place(word: u64) -> String {
    (super::THE_LAYER_SAYS.get().unwrap_or(&super::TheLayerSays::NOTHING).place)(word)
}

fn seen(handle: TextureHandle) -> Option<SeenByAHandle> {
    SEEN.get().and_then(|seen| seen(handle))
}

/// Looks for a request beside `book`, a frame of `draws_of_the_frame_shown` having been
/// shown: there before the game starts, or put there in play. Whether the book is to write
/// the frame that begins whole, for the pictures of every target.
pub(super) fn every_target_is_asked(book: &Path, draws_of_the_frame_shown: u64) -> bool {
    let request = file_of_a_request(book);
    // One question to the file system a frame: there is no file but for a request.
    if let Ok(text) = std::fs::read_to_string(&request) {
        let _ = std::fs::remove_file(&request);
        if text.trim() == "uses of memory" {
            super::uses::ask();
        } else if text.trim() == "rays of the scene" {
            crate::rays::scene_written_down::ask();
        } else if super::trial::a_request_was_read(&text) || super::values::a_request_was_read(&text) {
        } else if !super::inputs::a_request_was_read(&text) {
            pictures().is_asked(wanted_of(&text));
            // On from here, so that the frames' beginnings are told.
            ON.store(true, Ordering::Relaxed);
        }
    }
    ON.load(Ordering::Relaxed) && pictures().every_target_is_asked(draws_of_the_frame_shown)
}

/// The frame `frame` begins, a frame of `draws_of_the_frame_shown` having been shown;
/// `a_whole_frame_begins`: the book writes it down whole.
pub(super) fn a_frame_begins(frame: u64, a_whole_frame_begins: bool, draws_of_the_frame_shown: u64) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let mut pictures = pictures();
    pictures.a_frame_begins(frame, a_whole_frame_begins, draws_of_the_frame_shown);
    ON.store(pictures.is_asked_or_on(), Ordering::Relaxed);
}

/// The file the book writes the whole frame to that it has ready now: the book `book`
/// itself, or the book of the frame whose pictures were taken.
pub(super) fn file_of_the_whole_frame(book: &Path) -> PathBuf {
    match pictures().take_the_frame_with_pictures() {
        Some(frame) => book_of_a_frame_with_pictures(book, frame),
        None => book.to_path_buf(),
    }
}

fn add_a_line(file_beside: impl Fn(&Path) -> PathBuf, text: &str) {
    let written = super::file_of_a_frame().is_some_and(|book| {
        let file = std::fs::OpenOptions::new().create(true).append(true).open(file_beside(book));
        file.and_then(|mut file| writeln!(file, "{text}")).is_ok()
    });
    NOT_WRITTEN.fetch_add(u64::from(!written), Ordering::Relaxed);
}

/// Whether a request waits or runs: who records lists then says what their programs write.
pub fn is_asked_or_on() -> bool {
    ON.load(Ordering::Relaxed)
}

fn write(lines: impl IntoIterator<Item = Line>) {
    for line in lines {
        match line {
            Line::OfAPieceOfTheWholeFrame { piece, text } => super::with_the_book(|book| book.said_of_a_picture(piece, text)),
            Line::Watched(text) => add_a_line(file_of_what_is_watched, &text),
            Line::OfAFrame { frame, text } => add_a_line(|book| book_of_a_frame_with_pictures(book, frame), &text),
        }
    }
}

/// What the queue is to copy around each of `works`, which it commits now; `first_piece` as
/// `super::committed` answered. Nothing where nothing is copied around any of them.
pub fn around_these(works: &[Work], first_piece: Option<usize>) -> Option<Vec<AroundAPiece>> {
    if !ON.load(Ordering::Relaxed) {
        return None;
    }
    let (around, lines) = pictures().of_these(works, first_piece, &place, &seen);
    write(lines);
    around
        .iter()
        .any(|around| !around.in_front.is_empty() || !around.behind.is_empty())
        .then_some(around)
}

/// The GPU has run the copy `copy`, and `bytes` are its texels.
pub fn copied(copy: &CopyOfATarget, bytes: &[u8]) {
    let (Said { line, file }, frame) = {
        let mut pictures = pictures();
        (pictures.copied(copy, bytes, &place), pictures.frame())
    };
    if let (Some((name, bytes)), Some(book)) = (file, super::file_of_a_frame()) {
        let folder = folder_of_pictures(book, frame);
        let written = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(folder.join(name), bytes));
        NOT_WRITTEN.fetch_add(u64::from(written.is_err()), Ordering::Relaxed);
    }
    write(line);
}

/// The copy `copy` was not made: `why`, a row of the report.
pub fn was_not_copied(copy: &CopyOfATarget, why: &'static str) {
    let line = pictures().was_not_copied(copy, why, &place);
    write([line]);
}

/// Nothing more is copied in this request: `why`, a row of the report.
pub fn stop(why: &'static str) {
    pictures().stop(why);
}

pub(super) fn rows() -> Vec<(&'static str, u64)> {
    let named = |name: &str, count: u64| (count_name_kept_once(format!("pictures: {name}")), count);
    let not_written = NOT_WRITTEN.load(Ordering::Relaxed);
    let mut rows: Vec<_> = pictures().rows().map(|(name, count)| named(name, count)).collect();
    if not_written != 0 {
        rows.push(named("LINES OR FILES NOT WRITTEN", not_written));
    }
    rows
}
