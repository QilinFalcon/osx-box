//! The book of the streamed textures of the layer: which exist, which levels each holds, which
//! levels are leaving and after which list their tiles may go. It decides and counts; it makes
//! nothing and touches no Metal object. Who drives it acts on what it answers.
//!
//! It is told three things, in the game's order: the view of a texture was written from a
//! first level; it was written as "nothing"; the texture was given back.
//!
//! - **Made once.** A texture is made at the first view written from a level and ends when it
//!   is given back and the last list from before has run. It is never made again.
//! - **A level is brought once for as long as it stays.** Levels between a new, finer first
//!   level and the one held are to be brought. A level that was leaving and is wanted again
//!   before its tiles went is kept: its bytes are still there.
//! - **Leaving waits for the lists.** Levels the view no longer shows keep their tiles until
//!   every list from before the change has run.
use std::collections::BTreeMap;
use crate::fast_hash::{Map as HashMap};
use std::ops::Range;

/// A list by its place in the order of submission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ListNumber(pub u64);

/// What a texture is made from, asked only when it is to be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WholeTexture {
    pub level_count: u32,
    /// The bytes of all its levels, which is what it may come to hold.
    pub byte_count: u64,
}

/// What is to be done after a view was written from a level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AfterAViewWritten {
    /// These levels get tiles and bytes now.
    Bring { levels: Range<u32> },
    /// Nothing to bring: the levels shown are held, or fewer are shown than before.
    NothingToBring,
}

/// Levels of a texture whose tiles may go, or a whole texture that may end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MayGo {
    Levels { texture: u64, levels: Range<u32> },
    Texture { texture: u64 },
}

struct Life {
    whole: WholeTexture,
    /// The levels from here on have tiles; `level_count` where none has.
    first_level_with_tiles: u32,
    /// The first level the view shows; `level_count` for "nothing".
    first_level_shown: u32,
    /// The last list that could read the levels between the two numbers above.
    leaving_after: ListNumber,
    /// Given back: ends when `leaving_after` has run.
    given_back: bool,
}

pub struct StreamedTextureBook {
    byte_count_made: u64,
    lives: HashMap<u64, Life>,
    counts: BTreeMap<&'static str, u64>,
}

impl StreamedTextureBook {
    pub fn new() -> Self {
        Self {
            byte_count_made: 0,
            lives: HashMap::default(),
            counts: BTreeMap::new(),
        }
    }

    fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }

    /// The game wrote the view of `texture` from `first_level`. `whole` is asked if the
    /// texture is to be made; `last_list` is the last list submitted before this.
    pub fn view_written_from(
        &mut self,
        texture: u64,
        first_level: u32,
        whole: impl FnOnce() -> WholeTexture,
        last_list: ListNumber,
    ) -> AfterAViewWritten {
        if !self.lives.contains_key(&texture) {
            let whole = whole();
            self.byte_count_made += whole.byte_count;
            self.count("made");
            self.lives.insert(
                texture,
                Life {
                    whole,
                    first_level_with_tiles: whole.level_count,
                    first_level_shown: whole.level_count,
                    leaving_after: last_list,
                    given_back: false,
                },
            );
        }
        let life = self.lives.get_mut(&texture).expect("there before, or made above");
        let first_level = first_level.min(life.whole.level_count);
        let shown_before = std::mem::replace(&mut life.first_level_shown, first_level);
        if first_level > shown_before {
            life.leaving_after = last_list;
        }
        if first_level >= life.first_level_with_tiles {
            if first_level < shown_before {
                self.count("levels wanted again before their tiles went: kept");
            }
            return AfterAViewWritten::NothingToBring;
        }
        let levels = first_level..std::mem::replace(&mut life.first_level_with_tiles, first_level);
        self.count("levels brought, a change");
        AfterAViewWritten::Bring { levels }
    }

    /// The game wrote the record for "nothing" into the view of `texture`.
    pub fn view_written_as_nothing(&mut self, texture: u64, last_list: ListNumber) {
        if let Some(life) = self.lives.get_mut(&texture) {
            life.first_level_shown = life.whole.level_count;
            life.leaving_after = last_list;
        }
    }

    /// The game gave `texture` back.
    pub fn given_back(&mut self, texture: u64, last_list: ListNumber) {
        if let Some(life) = self.lives.get_mut(&texture) {
            life.first_level_shown = life.whole.level_count;
            life.leaving_after = last_list;
            life.given_back = true;
            self.count("given back");
        }
    }

    /// A list that writes levels of `texture` was submitted as `list`: nothing of the texture
    /// goes before that list has run.
    pub fn written_by(&mut self, texture: u64, list: ListNumber) {
        if let Some(life) = self.lives.get_mut(&texture) {
            life.leaving_after = life.leaving_after.max(list);
        }
    }

    /// `levels`, which this book said were to be brought, could not be: they have no tiles,
    /// and the next view written from one of them asks for them again. The view the game
    /// wrote stays as the game wrote it; whoever shows the texture stays on the coarser one.
    pub fn not_brought(&mut self, texture: u64, levels: &Range<u32>) {
        if let Some(life) = self.lives.get_mut(&texture) {
            life.first_level_with_tiles = life.first_level_with_tiles.max(levels.end);
            self.count("LEVELS NOT BROUGHT: THE COARSER VIEW STAYS, a change");
        }
    }

    /// The levels of `texture` that have tiles by this book; nothing for a texture it has not.
    pub fn levels_held(&self, texture: u64) -> Option<Range<u32>> {
        let life = self.lives.get(&texture)?;
        Some(life.first_level_with_tiles..life.whole.level_count)
    }

    /// The first level the view of `texture` shows; nothing where it shows none, or for a
    /// texture this book has not or that was given back.
    pub fn first_level_shown(&self, texture: u64) -> Option<u32> {
        let life = self.lives.get(&texture).filter(|life| !life.given_back)?;
        (life.first_level_shown < life.whole.level_count).then_some(life.first_level_shown)
    }

    /// Every list up to `run` has run: what may go now. Each answer is given once.
    pub fn lists_have_run(&mut self, run: ListNumber) -> Vec<MayGo> {
        let mut may_go = Vec::new();
        let mut ended = Vec::new();
        for (texture, life) in &mut self.lives {
            if life.leaving_after > run {
                continue;
            }
            if life.given_back {
                ended.push(*texture);
            } else if life.first_level_with_tiles < life.first_level_shown {
                let levels = std::mem::replace(&mut life.first_level_with_tiles, life.first_level_shown)..life.first_level_shown;
                may_go.push(MayGo::Levels { texture: *texture, levels });
            }
        }
        for texture in ended {
            let life = self.lives.remove(&texture).expect("found above");
            self.byte_count_made -= life.whole.byte_count;
            self.count("ended after its last list");
            may_go.push(MayGo::Texture { texture });
        }
        let levels_gone = may_go.iter().filter(|gone| matches!(gone, MayGo::Levels { .. })).count() as u64;
        if levels_gone != 0 {
            *self.counts.entry("levels gone after their last list, a change").or_default() += levels_gone;
        }
        may_go
    }

    /// The counts so far, with how many textures there are and the bytes they may hold.
    pub fn counts(&self) -> Vec<(&'static str, u64)> {
        let now = [
            ("alive now", self.lives.len() as u64),
            ("bytes of the whole textures alive", self.byte_count_made),
        ];
        self.counts.iter().map(|(what, count)| (*what, *count)).chain(now).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTURE: u64 = 0x1000;
    const WHOLE: WholeTexture = WholeTexture {
        level_count: 11,
        byte_count: 1 << 20,
    };

    fn count(book: &StreamedTextureBook, name: &str) -> u64 {
        book.counts().iter().find(|(what, _)| *what == name).map_or(0, |(_, count)| *count)
    }

    fn written(book: &mut StreamedTextureBook, first_level: u32, last_list: u64) -> AfterAViewWritten {
        book.view_written_from(TEXTURE, first_level, || WHOLE, ListNumber(last_list))
    }

    #[test]
    fn a_texture_is_made_once_and_only_the_levels_it_lacks_are_brought() {
        let mut book = StreamedTextureBook::new();
        assert_eq!(
            written(&mut book, 6, 0),
            AfterAViewWritten::Bring { levels: 6..11 }
        );
        assert_eq!(
            written(&mut book, 3, 1),
            AfterAViewWritten::Bring { levels: 3..6 }
        );
        assert_eq!(written(&mut book, 3, 2), AfterAViewWritten::NothingToBring);
        assert_eq!(count(&book, "made"), 1);
        assert_eq!(count(&book, "levels brought, a change"), 2);
    }

    #[test]
    fn levels_leaving_keep_their_tiles_until_the_last_list_from_before_has_run() {
        let mut book = StreamedTextureBook::new();
        written(&mut book, 2, 0);
        assert_eq!(written(&mut book, 5, 7), AfterAViewWritten::NothingToBring);
        assert_eq!(book.lists_have_run(ListNumber(6)), vec![]);
        assert_eq!(
            book.lists_have_run(ListNumber(7)),
            vec![MayGo::Levels {
                texture: TEXTURE,
                levels: 2..5
            }]
        );
        assert_eq!(book.lists_have_run(ListNumber(8)), vec![]);
        // What went is brought again when it is wanted again.
        assert_eq!(
            written(&mut book, 4, 9),
            AfterAViewWritten::Bring { levels: 4..5 }
        );
    }

    #[test]
    fn levels_wanted_again_before_their_tiles_went_are_kept_and_not_brought_again() {
        let mut book = StreamedTextureBook::new();
        written(&mut book, 2, 0);
        written(&mut book, 5, 7);
        assert_eq!(written(&mut book, 3, 7), AfterAViewWritten::NothingToBring);
        assert_eq!(count(&book, "levels wanted again before their tiles went: kept"), 1);
        // Only what is still not shown goes.
        assert_eq!(
            book.lists_have_run(ListNumber(7)),
            vec![MayGo::Levels {
                texture: TEXTURE,
                levels: 2..3
            }]
        );
    }

    #[test]
    fn nothing_and_the_giving_back_end_a_texture_after_the_last_list() {
        let mut book = StreamedTextureBook::new();
        written(&mut book, 8, 0);
        book.view_written_as_nothing(TEXTURE, ListNumber(3));
        assert_eq!(
            book.lists_have_run(ListNumber(3)),
            vec![MayGo::Levels {
                texture: TEXTURE,
                levels: 8..11
            }]
        );
        book.given_back(TEXTURE, ListNumber(5));
        assert_eq!(book.lists_have_run(ListNumber(4)), vec![]);
        assert_eq!(book.lists_have_run(ListNumber(5)), vec![MayGo::Texture { texture: TEXTURE }]);
        assert_eq!(count(&book, "alive now"), 0);
        assert_eq!(count(&book, "bytes of the whole textures alive"), 0);
        // The address may come again: it is a new texture then.
        assert!(matches!(written(&mut book, 8, 6), AfterAViewWritten::Bring { .. }));
        assert_eq!(count(&book, "made"), 2);
    }

    #[test]
    fn levels_written_by_a_list_stay_until_that_list_has_run() {
        let mut book = StreamedTextureBook::new();
        book.view_written_from(TEXTURE, 4, || WHOLE, ListNumber(3));
        assert_eq!(book.levels_held(TEXTURE), Some(4..11));
        book.view_written_from(TEXTURE, 8, || WHOLE, ListNumber(3));
        book.written_by(TEXTURE, ListNumber(5));
        assert_eq!(book.lists_have_run(ListNumber(4)), vec![]);
        assert_eq!(
            book.lists_have_run(ListNumber(5)),
            vec![MayGo::Levels {
                texture: TEXTURE,
                levels: 4..8
            }]
        );
        assert_eq!(book.levels_held(TEXTURE), Some(8..11));
        assert_eq!(book.levels_held(TEXTURE + 1), None);
    }

    #[test]
    fn the_first_level_shown_is_known_while_the_view_shows_one() {
        let mut book = StreamedTextureBook::new();
        assert_eq!(book.first_level_shown(TEXTURE), None);
        book.view_written_from(TEXTURE, 4, || WHOLE, ListNumber(1));
        assert_eq!(book.first_level_shown(TEXTURE), Some(4));
        book.view_written_as_nothing(TEXTURE, ListNumber(1));
        assert_eq!(book.first_level_shown(TEXTURE), None);
        book.view_written_from(TEXTURE, 6, || WHOLE, ListNumber(1));
        book.given_back(TEXTURE, ListNumber(1));
        assert_eq!(book.first_level_shown(TEXTURE), None);
    }
}
