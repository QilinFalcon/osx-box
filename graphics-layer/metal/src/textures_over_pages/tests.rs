use super::*;
use crate::list::RecordedList;
use crate::streamed_textures_of_the_layer::{DeviceMemory, HeapHandle, Staging, TilesOfALevel};
use std::cell::{Cell, RefCell};

/// 256 x 256 of 16 bytes a block: two levels of tiles, and the tail from level 2.
const DESCRIPTION: StreamedTextureDescription =
    StreamedTextureDescription { pixel_format_metal_number: 152, width: 256, height: 256, mip_count: 6, layer_count: 1, depth: 1 };
const TILE_COUNTS: [u32; 6] = [4, 1, 1, 0, 0, 0];

/// Makes nothing and writes down what is asked and what the entries become.
#[derive(Debug, Default)]
struct Asked {
    log: RefCell<Vec<String>>,
    handles: Cell<u64>,
    lists: Cell<u64>,
    maps_nothing: Cell<bool>,
}

impl Asked {
    fn handle(&self) -> TextureHandle {
        self.handles.set(self.handles.get() + 1);
        TextureHandle(self.handles.get())
    }

    fn say(&self, what: String) {
        self.log.borrow_mut().push(what);
    }

    fn log(&self) -> Vec<String> {
        self.log.take()
    }
}

impl HearsTheEntries for Asked {
    fn the_entry_of_a_texture_is_now(&self, texture: u64, entry: Option<HeapEntry>) {
        self.say(format!("{texture} shows {:?}", entry.map(|entry| entry.texture_id)));
    }
}

impl ListsOfTheLayer for Asked {
    fn commit(&self, _: &RecordedList) -> Option<ListNumber> {
        self.lists.set(self.lists.get() + 1);
        Some(ListNumber(self.lists.get()))
    }

    fn finished_up_to(&self) -> ListNumber {
        ListNumber(self.lists.get())
    }

    fn handed_in_up_to(&self) -> ListNumber {
        self.finished_up_to()
    }
}

impl StreamedTextureMaker for Asked {
    fn texture_over_pages(&self, _: StreamedTextureDescription) -> Option<MadeTexture> {
        Some(MadeTexture { handle: self.handle(), first_level_in_the_tail: 2, tile_counts: TILE_COUNTS.to_vec() })
    }

    fn map_pages(&self, textures: &[PagesOfATexture]) -> Vec<bool> {
        let levels = |of: &PagesOfATexture| of.boxes.iter().map(|of| of.level).collect::<Vec<_>>();
        let each: Vec<_> = textures.iter().map(|of| format!("{} {:?}", of.texture.0, levels(of))).collect();
        self.say(format!("map {}", each.join(", ")));
        vec![!self.maps_nothing.get(); textures.len()]
    }

    /// The id says which texture and from which level.
    fn view_from(&self, texture: TextureHandle, first_level: u32) -> Option<MadeView> {
        Some(MadeView { handle: self.handle(), resource_id: texture.0 * 10 + u64::from(first_level) })
    }

    fn let_a_texture_go(&self, texture: TextureHandle) {
        self.say(format!("{} goes", texture.0));
    }

    fn let_a_view_go(&self, _: TextureHandle) {}

    fn tile_measures(&self) -> Option<(bool, u64)> {
        unreachable!()
    }

    fn memory_of_the_device(&self) -> Option<DeviceMemory> {
        unreachable!()
    }

    fn texture(&self, _: StreamedTextureDescription) -> Option<MadeTexture> {
        unreachable!()
    }

    fn heap(&self, _: u32) -> Option<HeapHandle> {
        unreachable!()
    }

    fn let_a_heap_go(&self, _: HeapHandle) {}

    fn change_the_tiles(&self, _: TextureHandle, _: Option<HeapHandle>, _: &[TilesOfALevel], _: &[u32]) {}

    fn staging(&self, _: usize) -> Option<Staging> {
        unreachable!()
    }

    fn let_a_staging_go(&self, _: BufferHandle) {}
}

/// Levels from `first_level` on; of each of `levels` one page, whose place says the placement
/// and the level.
fn from(placement: u64, first_level: u32, levels: &[u32]) -> ShownOverPages {
    let section = BufferHandle(9);
    let boxes = levels.iter().map(|level| PagesOfABox { level: *level, tiles: [0, 0, 1, 1], section, first_page: 0 });
    let place = |level: &u32| placement * 10 + u64::from(*level);
    ShownOverPages {
        texture: 1,
        placement,
        description: DESCRIPTION,
        first_level,
        first_level_in_the_tail: 2,
        tile_counts: TILE_COUNTS.to_vec(),
        levels: LevelsOverPages { boxes: boxes.collect(), places: levels.iter().map(|level| (*level, vec![place(level)..place(level) + 1])).collect() },
    }
}

fn starts(gone: Vec<Gone>) -> Vec<Vec<u64>> {
    gone.into_iter().map(|gone| gone.places.into_iter().map(|place| place.start).collect()).collect()
}

/// Commits, and its list has run.
fn runs(textures: &mut TexturesOverPages, asked: &Asked) {
    textures.commit(asked, asked, asked).unwrap();
    textures.lists_have_run(asked, asked, asked.finished_up_to());
}

#[test]
fn new_levels_are_seen_once_a_list_behind_their_mapping_has_run() {
    let (asked, mut textures) = (Asked::default(), TexturesOverPages::default());
    textures.shows(&asked, &asked, from(1, 3, &[2]));
    let list = textures.commit(&asked, &asked, &asked).unwrap();
    textures.lists_have_run(&asked, &asked, ListNumber(list.0 - 1));
    assert_eq!((asked.log(), textures.list_the_entries_wait_for()), (vec!["map 1 [2]".to_string()], Some(list)));
    textures.lists_have_run(&asked, &asked, list);
    assert_eq!(asked.log(), ["1 shows Some(13)"]);
    // The same placement grows: the same texture.
    assert_eq!([1, 2].map(|placement| textures.first_level_with_pages(1, placement)), [Some(3), None]);
    textures.shows(&asked, &asked, from(1, 0, &[0, 1]));
    runs(&mut textures, &asked);
    assert_eq!(asked.log(), ["map 1 [0, 1]", "1 shows Some(10)"]);
    assert!(textures.gone().is_empty());
}

#[test]
fn levels_that_leave_are_hidden_at_once_and_only_then_gone() {
    let (asked, mut textures) = (Asked::default(), TexturesOverPages::default());
    textures.shows(&asked, &asked, from(1, 0, &[0, 1, 2]));
    runs(&mut textures, &asked);
    asked.log();
    textures.shows(&asked, &asked, from(1, 1, &[]));
    assert_eq!(asked.log(), ["1 shows Some(11)"]);
    assert_eq!(starts(textures.gone()), [[10]]);
    // Into the tail: it stays whole.
    textures.shows(&asked, &asked, from(1, 4, &[]));
    assert_eq!(starts(textures.gone()), [[11]]);
    asked.log();
    textures.shows_nothing(&asked, 1);
    let gone = textures.gone();
    assert_eq!(asked.log(), ["1 shows None"]);
    let places: Vec<_> = gone.into_iter().flat_map(|gone| TexturesOverPages::let_go(&asked, gone)).collect();
    assert_eq!((places, asked.log()), (vec![12..13], vec!["1 goes".to_string()]));
}

#[test]
fn a_texture_in_other_memory_is_another_and_the_one_before_is_seen_until_then() {
    let (asked, mut textures) = (Asked::default(), TexturesOverPages::default());
    textures.shows(&asked, &asked, from(1, 2, &[2]));
    runs(&mut textures, &asked);
    asked.log();
    textures.shows(&asked, &asked, from(2, 1, &[1, 2]));
    assert!(textures.gone().is_empty());
    runs(&mut textures, &asked);
    assert_eq!(asked.log(), ["map 3 [1, 2]", "1 shows Some(31)"]);
    assert_eq!(starts(textures.gone()), [[12]]);
}

#[test]
fn a_view_that_moved_on_before_its_list_had_run_is_never_seen() {
    let (asked, mut textures) = (Asked::default(), TexturesOverPages::default());
    textures.shows(&asked, &asked, from(1, 0, &[0, 1, 2]));
    let first = textures.commit(&asked, &asked, &asked).unwrap();
    textures.shows(&asked, &asked, from(1, 1, &[]));
    textures.lists_have_run(&asked, &asked, first);
    assert_eq!(asked.log(), ["map 1 [0, 1, 2]"]);
    runs(&mut textures, &asked);
    assert_eq!(asked.log(), ["1 shows Some(11)"]);
    assert_eq!(starts(textures.gone()), [[10]]);
    // One that shows nothing before its list has run is not seen at all.
    textures.shows(&asked, &asked, from(2, 0, &[0, 1, 2]));
    textures.shows_nothing(&asked, 1);
    runs(&mut textures, &asked);
    assert_eq!(starts(textures.gone()), [vec![11, 12], vec![20, 21, 22]]);
    assert_eq!(asked.log(), ["1 shows None"]);
}

#[test]
fn a_texture_the_device_does_not_keep_by_the_rule_or_map_shows_nothing_and_gives_its_places_back() {
    let (asked, mut textures) = (Asked::default(), TexturesOverPages::default());
    textures.shows(&asked, &asked, ShownOverPages { first_level_in_the_tail: 1, ..from(1, 2, &[2]) });
    assert_eq!((asked.log(), starts(textures.gone())), (vec!["1 shows None".to_string()], vec![vec![12]]));
    asked.maps_nothing.set(true);
    textures.shows(&asked, &asked, from(2, 2, &[2]));
    assert_eq!(textures.commit(&asked, &asked, &asked), None);
    assert_eq!((asked.log(), starts(textures.gone())), (vec!["map 2 [2]".to_string(), "1 shows None".to_string()], vec![vec![22]]));
}

#[test]
fn the_pages_of_all_textures_of_a_round_are_mapped_in_one_call_in_front_of_the_list() {
    let (asked, mut textures) = (Asked::default(), TexturesOverPages::default());
    for texture in [1, 2] {
        textures.shows(&asked, &asked, ShownOverPages { texture, ..from(1, 2, &[2]) });
    }
    assert!(asked.log().is_empty());
    runs(&mut textures, &asked);
    assert_eq!(asked.log(), ["map 1 [2], 2 [2]", "1 shows Some(12)", "2 shows Some(22)"]);
    // Nothing new to map: no call.
    textures.shows(&asked, &asked, from(1, 3, &[]));
    assert_eq!(textures.commit(&asked, &asked, &asked), None);
    assert_eq!(asked.log(), ["1 shows Some(13)"]);
}

#[test]
fn only_a_texture_asked_for_whole_is_named_by_lists_when_it_goes() {
    let (asked, mut textures) = (Asked::default(), TexturesOverPages::default());
    textures.shows(&asked, &asked, from(1, 1, &[1, 2]));
    assert_eq!(textures.whole(1), None);
    textures.shows_nothing(&asked, 1);
    textures.shows(&asked, &asked, from(2, 0, &[0, 1, 2]));
    assert!(textures.whole(1).is_some());
    textures.shows_nothing(&asked, 1);
    assert_eq!(textures.gone().iter().map(|gone| gone.is_named_by_lists).collect::<Vec<_>>(), [false, true]);
}
