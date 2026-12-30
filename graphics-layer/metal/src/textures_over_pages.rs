//! Streamed textures whose tiles are pages of the game's own memory: the bytes were put as Metal
//! keeps them ahead of time, so nobody copies them.
//!
//! The game's texture keeps its number here; a texture of the device stands for one *placement*
//! of it: the memory it has from the game's swapping it in until the next, while its levels only
//! become more, then fewer. A level that left loses its pages to the game, who puts other bytes
//! there; so one that comes again comes with a new placement. Whoever drives this counts them.
//!
//! - **Before it is seen.** The entry of new levels holds once a list committed behind their
//!   mapping has run: a list that runs already would read the entry before the pages.
//! - **After it was seen.** A coarser view, or nothing, holds at once. What it shows no more
//!   goes into `gone`: whoever drives this lets it go (`let_go`) when no list can read it. A
//!   list reads an entry when it runs, so only those handed in by then can have the one before;
//!   of a texture that lists name themselves (`whole`), those recorded by then can too.
//! - **Nothing is unmapped.** The pages stay in a texture no entry shows, until it goes.
use crate::heap::HeapEntry;
use crate::list::{BufferHandle, ListRecorder};
use crate::render_pass::TextureHandle;
use crate::streamed_texture::StreamedTextureDescription;
use crate::streamed_texture_book::ListNumber;
use crate::streamed_textures_of_the_layer::{HearsTheEntries, ListsOfTheLayer, MadeTexture, MadeView, StreamedTextureMaker};
use std::collections::{BTreeMap, VecDeque};
use crate::fast_hash::{Map as HashMap};
use std::ops::Range;

/// A box of tiles of a level, and the pages they are: one row of the box after the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PagesOfABox {
    pub level: u32,
    /// x, y, width and height in tiles; of the tail, one row.
    pub tiles: [u32; 4],
    /// A buffer that fills its heap from the heap's first byte on.
    pub section: BufferHandle,
    /// The first page, by its number in the section.
    pub first_page: u32,
}

/// The boxes one texture is to have mapped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagesOfATexture {
    pub texture: TextureHandle,
    pub boxes: Vec<PagesOfABox>,
}

/// Levels of a texture over their pages. A level of the tail stands for the whole tail.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelsOverPages {
    pub boxes: Vec<PagesOfABox>,
    /// The pages of each level, by the places the one who drives this knows them by.
    pub places: BTreeMap<u32, Vec<Range<u64>>>,
}

/// What a view of the game's shows from now on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownOverPages {
    /// The layer's number of the texture, and of the placement.
    pub texture: u64,
    pub placement: u64,
    pub description: StreamedTextureDescription,
    pub first_level: u32,
    /// Where the levels lie by the rule: of a texture made otherwise nothing is shown.
    pub first_level_in_the_tail: u32,
    pub tile_counts: Vec<u32>,
    /// The levels that have no pages yet (`first_level_with_pages`).
    pub levels: LevelsOverPages,
}

/// What no entry shows any more.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Gone {
    pub places: Vec<Range<u64>>,
    /// Lists that are recorded and not handed in may name the texture itself, not an entry.
    pub is_named_by_lists: bool,
    views: Vec<TextureHandle>,
    texture: Option<TextureHandle>,
}

struct Standing {
    placement: u64,
    texture: MadeTexture,
    first_level_with_pages: u32,
    places: BTreeMap<u32, Vec<Range<u64>>>,
    views: BTreeMap<u32, MadeView>,
    /// What the game's view shows, and what the entry does.
    wanted: u32,
    shown: Option<u32>,
    is_named_by_lists: bool,
}

impl Standing {
    fn gone(self) -> Gone {
        Gone {
            places: self.places.into_values().flatten().collect(),
            views: self.views.values().map(|view| view.handle).collect(),
            texture: Some(self.texture.handle),
            is_named_by_lists: self.is_named_by_lists,
        }
    }

    /// The pages of the levels in front of `first_level`; the tail stays with its last level.
    fn levels_gone_before(&mut self, first_level: u32) -> Option<Gone> {
        let staying = self.places.split_off(&first_level.min(self.texture.first_level_in_the_tail));
        let gone = std::mem::replace(&mut self.places, staying);
        let is_named_by_lists = self.is_named_by_lists;
        (!gone.is_empty()).then(|| Gone { places: gone.into_values().flatten().collect(), is_named_by_lists, ..Gone::default() })
    }
}

/// An entry that holds when its list has run.
#[derive(Clone, Copy, Debug)]
struct Coming {
    texture: u64,
    placement: u64,
    first_level: u32,
}

#[derive(Default)]
pub struct TexturesOverPages {
    /// Of each texture its placements, the newest last; the entry shows one of them.
    standing: HashMap<u64, Vec<Standing>>,
    coming: Vec<Coming>,
    /// What the next `commit` maps, all in one call, and for which texture and placement.
    to_map: Vec<(u64, u64, PagesOfATexture)>,
    coming_after: VecDeque<(ListNumber, Vec<Coming>)>,
    gone: Vec<Gone>,
    counts: BTreeMap<&'static str, u64>,
}

impl TexturesOverPages {
    fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }

    /// The levels of this placement from here on have their pages; nothing where none has.
    pub fn first_level_with_pages(&self, texture: u64, placement: u64) -> Option<u32> {
        let newest = self.standing.get(&texture)?.last()?;
        (newest.placement == placement).then_some(newest.first_level_with_pages)
    }

    /// The device's texture whose levels, all of them, have their pages, for lists to name it:
    /// whatever is committed after their `commit` can.
    pub fn whole(&mut self, texture: u64) -> Option<TextureHandle> {
        let newest = self.standing.get_mut(&texture)?.last_mut().filter(|newest| newest.first_level_with_pages == 0)?;
        newest.is_named_by_lists = true;
        Some(newest.texture.handle)
    }

    /// The game's view of a texture shows levels. Their places are this value's until they come
    /// back in a `Gone`, also where the texture is not shown after all.
    pub fn shows(&mut self, maker: &dyn StreamedTextureMaker, hears: &dyn HearsTheEntries, now: ShownOverPages) {
        let (number, placement, first_level) = (now.texture, now.placement, now.first_level);
        let mut standing = self.standing.remove(&number).unwrap_or_default();
        let is_over_its_pages = self.stands(maker, &mut standing, now);
        let newest = standing.last_mut().filter(|_| is_over_its_pages);
        let shown = newest.map(|newest| {
            newest.wanted = first_level;
            newest.shown
        });
        self.standing.insert(number, standing);
        let coming = Coming { texture: number, placement, first_level };
        match shown {
            None => self.shows_nothing(hears, number),
            Some(Some(shown)) if shown <= first_level => self.the_entry_shows(maker, hears, coming),
            Some(_) => self.coming.push(coming),
        }
    }

    /// Whether the newest of `standing` has every level of `now` over its pages.
    fn stands(&mut self, maker: &dyn StreamedTextureMaker, standing: &mut Vec<Standing>, now: ShownOverPages) -> bool {
        if standing.last().is_none_or(|newest| newest.placement != now.placement) {
            let made = maker.texture_over_pages(now.description);
            let why = match &made {
                None => Some("NOT SHOWN: THE DEVICE MADE NO TEXTURE OVER PAGES"),
                Some(made) if (made.first_level_in_the_tail, &made.tile_counts) != (now.first_level_in_the_tail, &now.tile_counts) => {
                    Some("NOT SHOWN: THE DEVICE KEEPS A TEXTURE OTHERWISE THAN ITS BYTES WERE PUT")
                }
                Some(_) => None,
            };
            if let Some(why) = why {
                self.count(why);
                self.gone.push(Gone {
                    places: now.levels.places.into_values().flatten().collect(),
                    texture: made.map(|made| made.handle),
                    ..Gone::default()
                });
                return false;
            }
            self.count("textures made over the game's pages");
            standing.push(Standing {
                placement: now.placement,
                texture: made.expect("looked at above"),
                first_level_with_pages: now.description.mip_count,
                places: BTreeMap::new(),
                views: BTreeMap::new(),
                wanted: now.first_level,
                shown: None,
                is_named_by_lists: false,
            });
        }
        let newest = standing.last_mut().expect("there before, or made above");
        if !now.levels.boxes.is_empty() {
            self.to_map.push((now.texture, now.placement, PagesOfATexture { texture: newest.texture.handle, boxes: now.levels.boxes }));
        }
        for (level, places) in now.levels.places {
            newest.places.entry(level).or_default().extend(places);
        }
        newest.first_level_with_pages = newest.first_level_with_pages.min(now.first_level);
        true
    }

    /// The game's view of the texture shows nothing.
    pub fn shows_nothing(&mut self, hears: &dyn HearsTheEntries, texture: u64) {
        hears.the_entry_of_a_texture_is_now(texture, None);
        self.to_map.retain(|(whose, ..)| *whose != texture);
        self.gone.extend(self.standing.remove(&texture).into_iter().flatten().map(Standing::gone));
    }

    fn the_entry_shows(&mut self, maker: &dyn StreamedTextureMaker, hears: &dyn HearsTheEntries, now: Coming) {
        let Some(standing) = self.standing.get_mut(&now.texture) else { return };
        // The game's view has moved on: what it shows now comes with a later list.
        let of_the_placement = |of: &Standing| of.placement == now.placement && of.wanted == now.first_level;
        let Some(place) = standing.iter().position(of_the_placement) else { return };
        let this = &mut standing[place];
        let made = this.views.get(&now.first_level).copied().or_else(|| maker.view_from(this.texture.handle, now.first_level));
        let Some(view) = made else { return self.count("NOT SHOWN: THE DEVICE MADE NO VIEW") };
        this.views.insert(now.first_level, view);
        this.shown = Some(now.first_level);
        hears.the_entry_of_a_texture_is_now(now.texture, Some(HeapEntry { address: 0, texture_id: view.resource_id, metadata: 0 }));
        self.gone.extend(this.levels_gone_before(now.first_level));
        self.gone.extend(standing.drain(..place).map(Standing::gone));
        self.count("entries of textures over the game's pages");
    }

    /// Maps the pages of everything shown since the last time: each call of the device's costs the
    /// kernel a change of all that is resident, so there is one for all of them.
    fn map(&mut self, maker: &dyn StreamedTextureMaker, hears: &dyn HearsTheEntries) {
        if self.to_map.is_empty() {
            return;
        }
        let (whose, pages): (Vec<_>, Vec<_>) = self.to_map.drain(..).map(|(texture, placement, pages)| ((texture, placement), pages)).unzip();
        let are_mapped = maker.map_pages(&pages);
        for ((texture, placement), _) in whose.into_iter().zip(are_mapped).filter(|(_, is_mapped)| !is_mapped) {
            self.count("NOT SHOWN: PAGES THE DEVICE DID NOT MAP");
            // A newer placement of the texture has pages of its own.
            if self.first_level_with_pages(texture, placement).is_some() {
                self.coming.retain(|coming| coming.texture != texture);
                self.shows_nothing(hears, texture);
            }
        }
    }

    /// Maps what is to be mapped, and submits the list the new entries wait for, where there are any.
    pub fn commit(&mut self, maker: &dyn StreamedTextureMaker, hears: &dyn HearsTheEntries, queue: &dyn ListsOfTheLayer) -> Option<ListNumber> {
        self.map(maker, hears);
        if self.coming.is_empty() {
            return None;
        }
        let Some(list) = queue.commit(&ListRecorder::new().finish()) else {
            // Tried again with the next round.
            self.count("not shown yet: a list the queue did not take");
            return None;
        };
        self.coming_after.push_back((list, std::mem::take(&mut self.coming)));
        Some(list)
    }

    /// The entries that wait for lists up to `finished` hold from now.
    pub fn lists_have_run(&mut self, maker: &dyn StreamedTextureMaker, hears: &dyn HearsTheEntries, finished: ListNumber) {
        while let Some((_, coming)) = self.coming_after.pop_front_if(|(list, _)| *list <= finished) {
            for now in coming {
                self.the_entry_shows(maker, hears, now);
            }
        }
    }

    pub fn list_the_entries_wait_for(&self) -> Option<ListNumber> {
        self.coming_after.front().map(|(list, _)| *list)
    }

    /// What no entry shows since this was asked last.
    pub fn gone(&mut self) -> Vec<Gone> {
        std::mem::take(&mut self.gone)
    }

    /// No list can read `gone` any more. The places are the caller's again.
    pub fn let_go(maker: &dyn StreamedTextureMaker, gone: Gone) -> Vec<Range<u64>> {
        gone.views.into_iter().for_each(|view| maker.let_a_view_go(view));
        gone.texture.into_iter().for_each(|texture| maker.let_a_texture_go(texture));
        gone.places
    }

    pub fn counts(&self) -> Vec<(&'static str, u64)> {
        let now = ("textures over the game's pages now", self.standing.values().map(|of| of.len() as u64).sum());
        self.counts.iter().map(|(what, count)| (*what, *count)).chain([now]).collect()
    }
}

#[cfg(test)]
mod tests;
