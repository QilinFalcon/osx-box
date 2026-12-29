//! The streamed textures whose bytes were put ahead of time as Metal keeps them: the game's own
//! pages are the texture's, so nothing is read or copied and no call of the game's waits.
//!
//! `ViewsInPlace` is what the game's calls say, behind the one lock: only what a view shows last
//! counts, so a texture is noted once however often its view is written before the bringing
//! thread comes to it. The bringing thread finds the pages of its levels while it holds that lock:
//! a call of the game's that gives them up says so first and waits for the lock.
//! `graphics_layer_metal::textures_over_pages` does the rest.
use super::held_for_the_games_lists::HeldForTheGamesLists;
use super::*;
use crate::live::pages_the_gpu_reads;
use crate::live::textures_in_the_heap::StreamedTexturesInTheHeap;
use crate::platform::start::started;
use crate::resources::tiles_of_metal::{TILE_BYTE_COUNT, TilesOfMetal, boxes_of_tiles};
use graphics_layer_metal::streamed_texture::levels_given_tiles;
use graphics_layer_metal::textures_over_pages::{Gone, LevelsOverPages, PagesOfABox, ShownOverPages, TexturesOverPages};

/// What the view of a texture shows.
#[derive(Clone, Copy, Debug)]
pub(super) struct ViewInPlace {
    /// The layer's number of the texture.
    number: u64,
    /// Of the memory it lies in, counted (`textures_over_pages`).
    placement: u64,
    described: Described,
    /// Nothing for the record for "nothing".
    first_level: Option<u32>,
    /// The view has left levels of this placement.
    has_left_levels: bool,
    /// When the change was written that the bringing thread has not come to yet.
    noted: Option<Instant>,
}

#[derive(Debug)]
enum Change {
    /// By the game's texture.
    Shows(usize, ViewInPlace, Instant),
    ShowsNothing { number: u64 },
}

#[derive(Default)]
pub(super) struct ViewsInPlace {
    /// By the game's texture.
    views: HashMap<usize, ViewInPlace>,
    /// The game's textures with a change.
    noted: VecDeque<usize>,
    /// The layer's numbers of textures given back.
    given_back: Vec<u64>,
    newest_placement: u64,
}

impl ViewsInPlace {
    pub(super) fn has(&self, games_texture: usize) -> bool {
        self.views.contains_key(&games_texture)
    }

    pub(super) fn has_changes(&self) -> bool {
        !self.noted.is_empty() || !self.given_back.is_empty()
    }

    fn note(&mut self, games_texture: usize, view: ViewInPlace) {
        let is_noted = view.noted.is_some();
        self.views.insert(games_texture, ViewInPlace { noted: view.noted.or_else(|| Some(Instant::now())), ..view });
        if !is_noted {
            self.noted.push_back(games_texture);
        }
    }

    pub(super) fn is_written_from(&mut self, games_texture: usize, number: u64, described: Described, first_level: u32) {
        let before = self.views.get(&games_texture).copied();
        // A level that left lost its pages, so it comes again in others.
        let goes_on = before.filter(|before| {
            let grows = before.first_level.is_none_or(|before| first_level < before);
            before.first_level.is_some() && before.described.memory_address == described.memory_address && !(grows && before.has_left_levels)
        });
        let noted = before.and_then(|before| before.noted);
        let view = match goes_on {
            Some(before) => ViewInPlace {
                has_left_levels: before.has_left_levels || before.first_level.is_some_and(|before| first_level > before),
                first_level: Some(first_level),
                ..before
            },
            None => {
                self.newest_placement += 1;
                ViewInPlace { number, placement: self.newest_placement, described, first_level: Some(first_level), has_left_levels: false, noted }
            }
        };
        self.note(games_texture, view);
    }

    pub(super) fn is_written_as_nothing(&mut self, games_texture: usize) {
        if let Some(view) = self.views.get(&games_texture).copied() {
            self.note(games_texture, ViewInPlace { first_level: None, ..view });
        }
    }

    pub(super) fn is_given_back(&mut self, games_texture: usize) {
        if let Some(view) = self.views.remove(&games_texture) {
            self.noted.retain(|noted| *noted != games_texture);
            self.given_back.push(view.number);
        }
    }

    fn next_change(&mut self) -> Option<Change> {
        if let Some(number) = self.given_back.pop() {
            return Some(Change::ShowsNothing { number });
        }
        let games_texture = self.noted.pop_front()?;
        let view = self.views.get_mut(&games_texture)?;
        let written = view.noted.take()?;
        Some(match view.first_level {
            Some(_) => Change::Shows(games_texture, *view, written),
            None => Change::ShowsNothing { number: view.number },
        })
    }
}

impl Described {
    pub(super) fn tiles(&self) -> Result<TilesOfMetal, &'static str> {
        let LevelLayout::Blocks(blocks) = self.layout()? else { return Err("NOT SHOWN: BYTES IN TILES OF A TEXTURE NOT IN BLOCKS") };
        TilesOfMetal::new(*blocks.description()).ok_or("NOT SHOWN: BYTES IN TILES OF A TEXTURE NO SUCH LAYOUT IS FOR")
    }
}

/// The pages the tiles of `levels` are.
fn levels_over_pages(layer: &Layer, tiles: &TilesOfMetal, memory_address: u64, levels: Vec<u32>) -> Result<LevelsOverPages, &'static str> {
    let mut over = LevelsOverPages::default();
    for level in levels {
        let (Some(bytes), Some(across)) = (tiles.bytes_of_the_tiles(level), tiles.tiles_across(level)) else { continue };
        let bytes = BytesOfTheGame { address: memory_address + bytes.start, byte_count: bytes.end - bytes.start };
        let parts = (layer.parts_to_copy)(bytes).ok_or("NOT SHOWN: PAGES OF A TEXTURE THAT STAND IN NO BUFFER")?;
        for part in parts {
            let begins = part.bytes.address - bytes.address;
            if [begins, part.offset, part.bytes.byte_count].iter().any(|count| count % TILE_BYTE_COUNT != 0) {
                return Err("NOT SHOWN: A TEXTURE THAT DOES NOT BEGIN WITH A PAGE OF METAL'S");
            }
            let place = (layer.place_in_a_section)(part.buffer, part.offset).ok_or("NOT SHOWN: A TEXTURE IN MEMORY THAT IS NO SECTION")?;
            over.places.entry(level).or_default().push(place..place + part.bytes.byte_count);
            let mut first_page = (part.offset / TILE_BYTE_COUNT) as u32;
            let count = (part.bytes.byte_count / TILE_BYTE_COUNT) as u32;
            for tiles in boxes_of_tiles((begins / TILE_BYTE_COUNT) as u32, count, across) {
                over.boxes.push(PagesOfABox { level, tiles, section: part.buffer, first_page });
                first_page += tiles[2] * tiles[3];
            }
        }
    }
    Ok(over)
}

/// The bringing thread's half.
#[derive(Default)]
pub(super) struct BroughtInPlace {
    textures: TexturesOverPages,
    /// What lists name themselves, and what only entries showed.
    held: HeldForTheGamesLists<Gone>,
    held_for_entries: HeldForTheGamesLists<Gone, ListNumber>,
    /// When the views were written whose entries wait for a list.
    written: VecDeque<(ListNumber, Vec<Instant>)>,
}

impl BroughtInPlace {
    /// With the lock held from the taking of the change: the pages are the texture's then, and are
    /// known as such (`pages_the_gpu_reads`) before the game can give them up.
    fn shown(&self, layer: &Layer, view: &ViewInPlace, first_level: u32) -> Result<ShownOverPages, &'static str> {
        let tiles = view.described.tiles()?;
        let description = view.described.description;
        let has_pages_from = self.textures.first_level_with_pages(view.number, view.placement);
        let levels = first_level..has_pages_from.unwrap_or(description.mip_count);
        let first_level_in_the_tail = tiles.first_level_of_the_tail();
        let levels = match levels.is_empty() {
            true => Vec::new(),
            false => levels_given_tiles(&levels, first_level_in_the_tail, has_pages_from.is_some()),
        };
        let levels = levels_over_pages(layer, &tiles, view.described.memory_address as u64, levels)?;
        levels.places.values().for_each(|places| pages_the_gpu_reads::are_read(places));
        let (texture, placement, tile_counts) = (view.number, view.placement, tiles.tile_counts());
        Ok(ShownOverPages { texture, placement, description, first_level, first_level_in_the_tail, tile_counts, levels })
    }

    /// Everything noted, then what the lists that have run bring to light and let go.
    pub(super) fn one_round(&mut self, layer: &Layer) {
        let hears = &StreamedTexturesInTheHeap;
        let mut written = Vec::new();
        let mut shown = Vec::new();
        loop {
            let mut shared = layer.shared();
            let Some(change) = shared.in_place.next_change() else { break };
            match change {
                Change::ShowsNothing { number } => {
                    drop(shared);
                    self.textures.shows_nothing(hears, number);
                }
                Change::Shows(games_texture, view, when) => match self.shown(layer, &view, view.first_level.expect("it shows levels")) {
                    Ok(now) => {
                        drop(shared);
                        written.push(when);
                        shown.push((games_texture, view.number));
                        self.textures.shows(layer.maker, hears, now);
                    }
                    Err(why) => {
                        shared.count(why);
                        drop(shared);
                        self.textures.shows_nothing(hears, view.number);
                    }
                },
            }
        }
        if let Some(list) = self.textures.commit(layer.maker, hears, &layer.queue) {
            layer.shared().said.written(&Written { list, textures: Vec::new() });
            self.written.push_back((list, written));
        }
        for (games_texture, number) in shown {
            layer.it_stands_once_brought(games_texture, number, || self.textures.whole(number));
        }
        let finished = layer.queue.finished_up_to();
        self.textures.lists_have_run(layer.maker, hears, finished);
        let (named, gone) = self.textures.gone().into_iter().partition(|gone| gone.is_named_by_lists);
        // The entries are written: a list handed in from now on does not find these.
        let mut gone = self.held_for_entries.hold_and_release(gone, || layer.queue.handed_in_up_to(), finished);
        gone.extend(match started() {
            Some(started) => self.held.hold_and_release(named, || started.queues.lists.moment(), started.lists_run_by_now()),
            // Without the layer's queues no list of the game's is recorded that could name them.
            None => named,
        });
        for gone in gone {
            pages_the_gpu_reads::are_read_no_more(&TexturesOverPages::let_go(layer.maker, gone));
        }
        let mut shared = layer.shared();
        while let Some((_, written)) = self.written.pop_front_if(|(list, _)| *list <= finished) {
            written.into_iter().for_each(|written| shared.from_a_rewrite_to_the_entry.add(written.elapsed()));
        }
        shared.counts_in_place = self.textures.counts();
        shared.counts_in_place.push(("levels and textures over the game's pages, held until lists have run", self.held_count()));
    }

    pub(super) fn list_the_entries_wait_for(&self) -> Option<ListNumber> {
        self.textures.list_the_entries_wait_for()
    }

    fn held_count(&self) -> u64 {
        self.held.held_count() + self.held_for_entries.held_count()
    }

    /// Whether something waits for the game's lists to run.
    pub(super) fn holds_something(&self) -> bool {
        self.held_count() != 0
    }
}

#[cfg(test)]
mod tests;
