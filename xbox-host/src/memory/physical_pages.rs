//! The console's physical pages: 64 KiB each, named by a word, mapped wherever the game likes
//! and at several addresses at once.
//!
//! A page's word is its number times 16 (a page of 64 KiB counted in pages of 4 KiB): the
//! game packs the number into 21 bits and shifts it back. The pages of one request lie in one
//! section, one behind the other, so that a mapping of all of them is a single run.
use super::kinds::PAGE_64K;
use super::{Bytes, Section};
use range_alloc::RangeAllocator;
use rangemap::RangeMap;
use std::collections::BTreeMap;

const PAGE_NUMBERS: u32 = 1 << 21;
const WORD_OF_A_PAGE: u64 = 16;
/// In the place of a page's word: the address shows nothing from now on.
pub const NO_PAGE: u64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NoPages {
    #[error("the game was given no page with the word {0:#x}, or has freed it")]
    NotGiven(u64),
    #[error("some of the bytes at {0:#x} show no pages")]
    NothingShown(u64),
    #[error("an address between two pages")]
    BetweenPages,
    #[error("no numbers left for so many pages")]
    NoNumbers,
}

/// Bytes of a section shown at an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub view: Bytes,
    pub section: Section,
    pub offset: u64,
}

#[derive(Clone, Copy, Debug)]
struct Taken {
    section: Section,
    page_count: u32,
    pages_not_freed: u32,
}

/// What is shown at an address, by the difference to it: neighbours that go on in the same
/// section are then one entry of the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    section: Section,
    address_less_offset: u64,
}

#[derive(Debug)]
pub struct PhysicalPages {
    numbers: RangeAllocator<u32>,
    /// By the number of the first page.
    taken: BTreeMap<u32, Taken>,
    freed: std::collections::BTreeSet<u32>,
    shown: RangeMap<u64, Shown>,
    /// All their pages are freed, and some of them still shown.
    ended: Vec<Section>,
}

impl Default for PhysicalPages {
    fn default() -> Self {
        // Number 0 is not given out: its word is `NO_PAGE`.
        Self {
            numbers: RangeAllocator::new(1..PAGE_NUMBERS),
            taken: BTreeMap::new(),
            freed: std::collections::BTreeSet::new(),
            shown: RangeMap::new(),
            ended: Vec::new(),
        }
    }
}

fn number_of(word: u64) -> Result<u32, NoPages> {
    let number = u32::try_from(word / WORD_OF_A_PAGE).map_err(|_| NoPages::NotGiven(word))?;
    if word.is_multiple_of(WORD_OF_A_PAGE) { Ok(number) } else { Err(NoPages::NotGiven(word)) }
}

fn view_of(at: u64, page_count: u64) -> Result<Bytes, NoPages> {
    if at.is_multiple_of(PAGE_64K) { Ok(Bytes { at, count: page_count * PAGE_64K }) } else { Err(NoPages::BetweenPages) }
}

impl PhysicalPages {
    /// The words of the pages of `section`, which is that many pages long.
    pub fn take(&mut self, section: Section, page_count: u32) -> Result<impl Iterator<Item = u64> + use<>, NoPages> {
        let numbers = self.numbers.allocate_range(page_count).map_err(|_| NoPages::NoNumbers)?;
        self.taken.insert(numbers.start, Taken { section, page_count, pages_not_freed: page_count });
        Ok(numbers.map(|number| u64::from(number) * WORD_OF_A_PAGE))
    }

    fn place_of(&self, word: u64) -> Result<(u32, Section, u64), NoPages> {
        let number = number_of(word)?;
        let (&first, taken) = self.taken.range(..=number).next_back().ok_or(NoPages::NotGiven(word))?;
        if number - first >= taken.page_count || self.freed.contains(&number) {
            return Err(NoPages::NotGiven(word));
        }
        Ok((first, taken.section, u64::from(number - first) * PAGE_64K))
    }

    /// The runs that show `pages` (address, page's word) in the order given, or nothing if one
    /// of them cannot be shown.
    pub fn runs(&self, pages: impl IntoIterator<Item = (u64, u64)>) -> Result<Vec<Run>, NoPages> {
        let mut runs: Vec<Run> = Vec::new();
        for (at, word) in pages {
            let view = view_of(at, 1)?;
            let (_, section, offset) = self.place_of(word)?;
            match runs.last_mut() {
                Some(run) if run.section == section && run.view.at + run.view.count == at && run.offset + run.view.count == offset => {
                    run.view.count += PAGE_64K;
                }
                _ => runs.push(Run { view, section, offset }),
            }
        }
        Ok(runs)
    }

    /// The runs that show at `at` what is shown at `source` now.
    pub fn runs_as_shown_at(&self, at: u64, byte_count: u64, source: u64) -> Result<Vec<Run>, NoPages> {
        let wanted = source..source + byte_count;
        if self.shown.gaps(&wanted).next().is_some() {
            return Err(NoPages::NothingShown(source));
        }
        let run = |(range, shown): (std::ops::Range<u64>, &Shown)| {
            let (start, end) = (range.start.max(wanted.start), range.end.min(wanted.end));
            Run {
                view: Bytes { at: at + (start - wanted.start), count: end - start },
                section: shown.section,
                offset: start - shown.address_less_offset,
            }
        };
        Ok(self.shown.overlapping(&wanted).map(|(range, shown)| run((range.clone(), shown))).collect())
    }

    /// Where the bytes of `pages` lie in this process, from `offset` in the first page on.
    pub fn places(&self, pages: &[u64], offset: u64, byte_count: u64) -> Result<Vec<Bytes>, NoPages> {
        let end = offset + byte_count;
        let in_a_row = pages.iter().enumerate().map(|(index, word)| (index as u64 * PAGE_64K, *word));
        let place = |run: Run| {
            let (start, end) = (run.view.at.max(offset), (run.view.at + run.view.count).min(end));
            Bytes { at: run.section.at + run.offset + (start - run.view.at), count: end - start }
        };
        Ok(self.runs(in_a_row)?.into_iter().map(place).collect())
    }

    pub fn is_shown(&mut self, run: Run) {
        // An offset can be past the address only in a test; the difference wraps back when read.
        let shown = Shown { section: run.section, address_less_offset: run.view.at.wrapping_sub(run.offset) };
        self.shown.insert(run.view.at..run.view.at + run.view.count, shown);
    }

    /// The parts of `bytes` that show pages: they show none from now on.
    pub fn hide(&mut self, bytes: Bytes) -> Vec<Bytes> {
        let hidden = bytes.at..bytes.at + bytes.count;
        let parts = self
            .shown
            .overlapping(&hidden)
            .map(|(range, _)| (range.start.max(hidden.start), range.end.min(hidden.end)))
            .map(|(start, end)| Bytes { at: start, count: end - start })
            .collect();
        self.shown.remove(hidden);
        parts
    }

    /// The parts of `bytes` that show no pages.
    pub fn without_pages(&self, bytes: Bytes) -> Vec<Bytes> {
        let wanted = bytes.at..bytes.at + bytes.count;
        self.shown.gaps(&wanted).map(|range| Bytes { at: range.start, count: range.end - range.start }).collect()
    }

    fn is_shown_somewhere(&self, section: Section) -> bool {
        self.shown.iter().any(|(_, shown)| shown.section == section)
    }

    /// For each section, how many pages it has and how many of each stretch of `stretch` pages are shown at
    /// some address: a page shown nowhere holds nothing the game can reach.
    pub fn shown_by_stretch(&self, stretch: u32) -> Vec<(u32, Vec<u32>)> {
        let sections = self.taken.values().map(|taken| {
            let mut is_shown = vec![false; taken.page_count as usize];
            for (addresses, shown) in self.shown.iter().filter(|(_, shown)| shown.section == taken.section) {
                let first = addresses.start.wrapping_sub(shown.address_less_offset) / PAGE_64K;
                let count = (addresses.end - addresses.start) / PAGE_64K;
                let last = (first + count).min(is_shown.len() as u64);
                is_shown[first.min(last) as usize..last as usize].fill(true);
            }
            let by_stretch = is_shown.chunks(stretch as usize).map(|pages| pages.iter().filter(|page| **page).count() as u32);
            (taken.page_count, by_stretch.collect())
        });
        sections.collect()
    }

    /// Where each section stands and how many pages it has.
    pub fn sections(&self) -> Vec<(u64, u32)> {
        self.taken.values().map(|taken| (taken.section.at, taken.page_count)).collect()
    }

    /// The sections nobody can see any more, whose pages are all freed. Each is told once.
    pub fn let_go(&mut self) -> Vec<Section> {
        let (still_shown, gone) = std::mem::take(&mut self.ended).into_iter().partition(|section| self.is_shown_somewhere(*section));
        self.ended = still_shown;
        gone
    }

    /// The game frees a page. Where it is shown it stays, until something else is shown there.
    pub fn free(&mut self, word: u64) -> Result<(), NoPages> {
        let (first, section, _) = self.place_of(word)?;
        let taken = self.taken.get_mut(&first).ok_or(NoPages::NotGiven(word))?;
        taken.pages_not_freed -= 1;
        if taken.pages_not_freed != 0 {
            self.freed.insert(number_of(word)?);
            return Ok(());
        }
        let numbers = first..first + taken.page_count;
        self.taken.remove(&first);
        self.freed.retain(|number| !numbers.contains(number));
        self.numbers.free_range(numbers);
        self.ended.push(section);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: Section = Section { handle: 1, at: 0x1000_0000 };
    const SECOND: Section = Section { handle: 2, at: 0x2000_0000 };
    const AT: u64 = 0x7000_0000;

    fn with_pages(section: Section, page_count: u32) -> (PhysicalPages, Vec<u64>) {
        let mut pages = PhysicalPages::default();
        let words = pages.take(section, page_count).unwrap().collect();
        (pages, words)
    }

    fn in_a_row(at: u64, words: &[u64]) -> Vec<(u64, u64)> {
        words.iter().enumerate().map(|(index, word)| (at + index as u64 * PAGE_64K, *word)).collect()
    }

    fn show(pages: &mut PhysicalPages, at: u64, words: &[u64]) {
        for run in pages.runs(in_a_row(at, words)).unwrap() {
            pages.is_shown(run);
        }
    }

    #[test]
    fn a_word_comes_back_from_the_21_bits_the_game_keeps() {
        let (_, words) = with_pages(FIRST, PAGE_NUMBERS - 1);
        for word in [words[0], *words.last().unwrap()] {
            assert_eq!((word >> 4 & 0x1f_ffff) << 4, word);
        }
    }

    #[test]
    fn neighbours_are_one_run_and_a_jump_or_another_section_starts_a_new_one() {
        let (mut pages, words) = with_pages(FIRST, 4);
        let others: Vec<u64> = pages.take(SECOND, 1).unwrap().collect();
        let runs = pages.runs(in_a_row(AT, &[words[0], words[1], words[3], others[0]])).unwrap();
        let said: Vec<_> = runs.iter().map(|run| (run.view.at - AT, run.view.count / PAGE_64K, run.section.handle, run.offset)).collect();
        assert_eq!(said, [(0, 2, 1, 0), (2 * PAGE_64K, 1, 1, 3 * PAGE_64K), (3 * PAGE_64K, 1, 2, 0)]);
    }

    #[test]
    fn a_freed_page_cannot_be_shown_or_freed_and_the_last_one_ends_the_section() {
        let (mut pages, words) = with_pages(FIRST, 2);
        show(&mut pages, AT, &words[..1]);
        assert_eq!(pages.free(words[0]), Ok(()));
        assert_eq!(pages.free(words[0]), Err(NoPages::NotGiven(words[0])));
        assert_eq!(pages.runs([(AT, words[0])]), Err(NoPages::NotGiven(words[0])));
        assert_eq!((pages.free(words[1]), pages.let_go()), (Ok(()), vec![]), "a page of it is shown");
        pages.hide(Bytes { at: AT, count: PAGE_64K });
        assert_eq!((pages.let_go(), pages.let_go()), (vec![FIRST], vec![]));
        assert_eq!(pages.runs([(AT, words[1])]), Err(NoPages::NotGiven(words[1])));
        assert_eq!(pages.take(SECOND, 2).unwrap().collect::<Vec<_>>(), words, "the numbers are free again");
    }

    #[test]
    fn a_page_shown_twice_is_hidden_at_one_address_and_stays_at_the_other() {
        let (mut pages, words) = with_pages(FIRST, 2);
        show(&mut pages, AT, &words);
        show(&mut pages, 2 * AT, &words);
        let second_page = Bytes { at: AT + PAGE_64K, count: PAGE_64K };
        assert_eq!(pages.hide(Bytes { at: AT + PAGE_64K, count: 4 * PAGE_64K }), [second_page]);
        assert_eq!(pages.without_pages(Bytes { at: AT, count: 2 * PAGE_64K }), [second_page]);
        assert_eq!(pages.without_pages(Bytes { at: 2 * AT, count: 2 * PAGE_64K }), []);
    }

    #[test]
    fn bytes_over_pages_lie_in_as_many_places_as_the_pages() {
        let (mut pages, words) = with_pages(FIRST, 3);
        let other: Vec<u64> = pages.take(SECOND, 1).unwrap().collect();
        let over_all = [words[1], words[2], other[0]];
        let expected = [Bytes { at: FIRST.at + PAGE_64K + 16, count: 2 * PAGE_64K - 16 }, Bytes { at: SECOND.at, count: 32 }];
        assert_eq!(pages.places(&over_all, 16, 2 * PAGE_64K + 16), Ok(expected.to_vec()));
        assert_eq!(pages.places(&words[..1], 16, 32), Ok(vec![Bytes { at: FIRST.at + 16, count: 32 }]));
        assert_eq!(pages.places(&[0], 0, 32), Err(NoPages::NotGiven(0)));
    }

    #[test]
    fn what_a_pool_shows_can_be_shown_elsewhere_but_not_a_hole_in_it() {
        let (mut pages, words) = with_pages(FIRST, 3);
        show(&mut pages, AT, &words);
        let run = Run { view: Bytes { at: 3 * AT, count: PAGE_64K }, section: FIRST, offset: PAGE_64K };
        assert_eq!(pages.runs_as_shown_at(3 * AT, PAGE_64K, AT + PAGE_64K), Ok(vec![run]));
        assert_eq!(pages.runs_as_shown_at(3 * AT, 4 * PAGE_64K, AT), Err(NoPages::NothingShown(AT)));
    }
}
