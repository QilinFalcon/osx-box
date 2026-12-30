//! The views of two marks, for the whole run and without a request: "a buffer with no size
//! of an element" and "a texture none of the layer's owners has". Which resources they are
//! on, and which places stage tables that hold them. Said in the run's report and, at the
//! end of a request for inputs, in `<book>.inputs` (`super::inputs`).
//!
//! A slot of a table is a copy and keeps of its view only the four words a program reads as
//! numbers: those words tell the views apart here. Views of the same words are one kind,
//! with each of the facts they were made with; a buffer without a size of an element reads
//! as four zeros, so all of those are one kind.
//!
//! The kinds said are those a table was staged with, the first 32 by their first staging:
//! most views that are made with a mark never stand in a staged table (in run 23 the
//! streamed textures' views of single levels used up the kinds, and those the lighting
//! read were not said).
//!
//! Nothing is followed unless a frame book is named (`follows`): the walk over a staged
//! table's slots and the lock here cost time at every staging.
//!
//! WHAT GOES WHEN: all of it, when the two marks are at 0.
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::fmt::Write as _;
use std::sync::{LazyLock, Mutex, PoisonError};

/// How many kinds are said: those staged first. Of each, how many facts and places are
/// kept. Choices: a bound on the report.
pub const KINDS_SAID: usize = 32;
/// How many kinds are kept, made or staged: a kind is made long before a table with it is
/// staged, and most that are made never are. A choice: a bound on the memory.
const KINDS_KEPT: usize = 2048;
const FACTS_KEPT_OF_A_KIND: usize = 8;
const PLACES_KEPT_OF_A_KIND: usize = 8;

struct Kind {
    mark: &'static str,
    read_as_numbers: [u32; 4],
    /// What was said of the resource and the view when one was made, and how often.
    made_as: Vec<(String, u64)>,
    /// The recorder's word of the place that staged a table with one, and how often.
    staged_at: Vec<(u64, u64)>,
}

#[derive(Default)]
pub struct Marked {
    kinds: Vec<Kind>,
    place_of_a_kind: HashMap<(&'static str, [u32; 4]), usize>,
    /// The kinds a table was staged with, in the order of their first staging.
    staged_in_order: Vec<usize>,
    /// Made or staged of a kind past those kept.
    of_other_kinds: u64,
}

fn count_in<Key: PartialEq>(counts: &mut Vec<(Key, u64)>, most: usize, key: impl FnOnce() -> Key, is: impl Fn(&Key) -> bool) {
    match counts.iter().position(|(of, _)| is(of)) {
        Some(at) => counts[at].1 += 1,
        None if counts.len() < most => counts.push((key(), 1)),
        None => {}
    }
}

impl Marked {
    fn kind(&mut self, mark: &'static str, read_as_numbers: [u32; 4]) -> Option<usize> {
        if let Some(at) = self.place_of_a_kind.get(&(mark, read_as_numbers)) {
            return Some(*at);
        }
        if self.kinds.len() == KINDS_KEPT {
            self.of_other_kinds += 1;
            return None;
        }
        self.kinds.push(Kind {
            mark,
            read_as_numbers,
            made_as: Vec::new(),
            staged_at: Vec::new(),
        });
        self.place_of_a_kind.insert((mark, read_as_numbers), self.kinds.len() - 1);
        Some(self.kinds.len() - 1)
    }

    /// A view with the mark `mark` was made; `facts` says its resource, itself and what
    /// each owner of textures said of it.
    pub fn made(&mut self, mark: &'static str, read_as_numbers: [u32; 4], facts: &str) {
        if let Some(at) = self.kind(mark, read_as_numbers) {
            count_in(
                &mut self.kinds[at].made_as,
                FACTS_KEPT_OF_A_KIND,
                || facts.to_string(),
                |of| of == facts,
            );
        }
    }

    /// A table with such a view in a slot was staged for a piece recorded at `place`.
    pub fn staged(&mut self, mark: &'static str, read_as_numbers: [u32; 4], place: u64) {
        if let Some(at) = self.kind(mark, read_as_numbers) {
            if self.kinds[at].staged_at.is_empty() {
                self.staged_in_order.push(at);
            }
            count_in(&mut self.kinds[at].staged_at, PLACES_KEPT_OF_A_KIND, || place, |of| *of == place);
        }
    }

    /// For each of the kinds staged first: a row for each way it was made and each place
    /// that staged it, with how often; a kind nobody staged is counted and not said.
    /// `place` says a recorder's word as the book says places. A kind has the number of its
    /// first staging, so the name of a row does not change through the run.
    pub fn rows(&self, place: &dyn Fn(u64) -> String) -> Vec<(String, u64)> {
        let mut rows = Vec::new();
        for (number, kind) in self.staged_in_order.iter().map(|at| &self.kinds[*at]).take(KINDS_SAID).enumerate() {
            let numbers = kind.read_as_numbers.map(|word| format!("{word:#x}")).join(" ");
            let of = format!("kind {number}, {}, read as numbers {numbers}", kind.mark);
            if kind.made_as.is_empty() {
                rows.push((format!("{of}: THE MAKING OF NONE WAS HEARD"), 1));
            }
            rows.extend(kind.made_as.iter().map(|(facts, count)| (format!("{of}: made as {facts}"), *count)));
            rows.extend(
                kind.staged_at
                    .iter()
                    .map(|(at, count)| (format!("{of}: staged at {}", place(*at)), *count)),
            );
        }
        let staged = self.staged_in_order.len();
        let others = [
            (
                format!("kinds staged past the first {KINDS_SAID}, not said"),
                staged.saturating_sub(KINDS_SAID) as u64,
            ),
            (
                "kinds made that no table was staged with, not said".to_string(),
                (self.kinds.len() - staged) as u64,
            ),
            (format!("made or staged of kinds past the {KINDS_KEPT} kept"), self.of_other_kinds),
        ];
        rows.extend(others.into_iter().filter(|(_, count)| *count != 0));
        rows
    }
}

static MARKED: LazyLock<Mutex<Marked>> = LazyLock::new(Mutex::default);

/// Whether the views of the two marks are followed, a frame book being named or not.
const fn follows_where(a_book_is_named: bool) -> bool {
    a_book_is_named
}

/// Whether the views of the two marks are followed in this run. Whoever would walk slots or
/// say facts for `made` and `staged` asks this first.
pub fn follows() -> bool {
    follows_where(super::a_book_is_named())
}

thread_local! {
    /// The recorder's word of the place this thread records a draw or a dispatch for.
    static PLACE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// This thread records a draw or a dispatch at `place` from now on.
pub fn this_thread_records_at(place: u64) {
    PLACE.set(place);
}

pub fn made(mark: &'static str, read_as_numbers: [u32; 4], facts: &str) {
    MARKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .made(mark, read_as_numbers, facts);
}

/// As `Marked::staged`, at the place this thread records at.
pub fn staged(mark: &'static str, read_as_numbers: [u32; 4]) {
    MARKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .staged(mark, read_as_numbers, PLACE.get());
}

fn rows_now() -> Vec<(String, u64)> {
    let place = super::THE_LAYER_SAYS.get().unwrap_or(&super::TheLayerSays::NOTHING).place;
    MARKED.lock().unwrap_or_else(PoisonError::into_inner).rows(&place)
}

/// The kinds so far, as text for the file of inputs.
pub(super) fn text() -> String {
    let mut text = "The views of the two marks so far in the run:\n".to_string();
    for (name, count) in rows_now() {
        let _ = writeln!(text, "  {name}: {count}");
    }
    text
}

pub(super) fn rows() -> Vec<(&'static str, u64)> {
    rows_now()
        .into_iter()
        .map(|(name, count)| (crate::report::count_name_kept_once(format!("marked: {name}")), count))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTURE: &str = "a texture none of the layer's owners has";

    #[test]
    fn views_of_the_same_words_are_one_kind_with_their_facts_and_the_places_that_staged_them() {
        let mut marked = Marked::default();
        marked.made(TEXTURE, [1, 2, 3, 4], "64 x 64, format 28");
        marked.made(TEXTURE, [1, 2, 3, 4], "64 x 64, format 28");
        marked.made(TEXTURE, [1, 2, 3, 4], "64 x 64, format 29");
        marked.staged(TEXTURE, [1, 2, 3, 4], 0x10);
        marked.staged(TEXTURE, [1, 2, 3, 4], 0x10);
        marked.staged(TEXTURE, [9, 9, 9, 9], 0x20);
        let first = format!("kind 0, {TEXTURE}, read as numbers 0x1 0x2 0x3 0x4");
        let second = format!("kind 1, {TEXTURE}, read as numbers 0x9 0x9 0x9 0x9");
        assert_eq!(
            marked.rows(&|place| format!("+{place:#x}")),
            vec![
                (format!("{first}: made as 64 x 64, format 28"), 2),
                (format!("{first}: made as 64 x 64, format 29"), 1),
                (format!("{first}: staged at +0x10"), 2),
                (format!("{second}: THE MAKING OF NONE WAS HEARD"), 1),
                (format!("{second}: staged at +0x20"), 1),
            ]
        );
    }

    #[test]
    fn a_kind_is_said_once_a_table_is_staged_with_it_however_many_were_made_before() {
        let mut marked = Marked::default();
        for number in 0..KINDS_SAID as u32 + 8 {
            marked.made(TEXTURE, [number, 0, 0, 0], "never staged");
        }
        marked.made(TEXTURE, [7, 7, 7, 7], "made late");
        marked.staged(TEXTURE, [7, 7, 7, 7], 0x30);
        let of = format!("kind 0, {TEXTURE}, read as numbers 0x7 0x7 0x7 0x7");
        assert_eq!(
            marked.rows(&|place| format!("+{place:#x}")),
            vec![
                (format!("{of}: made as made late"), 1),
                (format!("{of}: staged at +0x30"), 1),
                (
                    "kinds made that no table was staged with, not said".to_string(),
                    KINDS_SAID as u64 + 8
                ),
            ]
        );
    }

    #[test]
    fn kinds_staged_past_those_said_and_kinds_past_those_kept_are_counted() {
        let mut marked = Marked::default();
        for number in 0..KINDS_SAID as u32 + 2 {
            marked.staged(TEXTURE, [number, 0, 0, 0], 0x40);
        }
        let rows = marked.rows(&|place| place.to_string());
        assert_eq!(rows.len(), 2 * KINDS_SAID + 1);
        assert_eq!(
            rows[2 * KINDS_SAID],
            (format!("kinds staged past the first {KINDS_SAID}, not said"), 2)
        );
        for number in 0..KINDS_KEPT as u32 + 3 {
            marked.made(TEXTURE, [number, 1, 0, 0], "of a kind");
        }
        let rows = marked.rows(&|place| place.to_string());
        let past = KINDS_SAID as u64 + 2 + 3;
        assert_eq!(
            rows.last(),
            Some(&(format!("made or staged of kinds past the {KINDS_KEPT} kept"), past))
        );
    }

    #[test]
    fn nothing_is_followed_where_no_frame_book_is_named() {
        assert!(!follows_where(false));
        assert!(follows_where(true));
    }
}
