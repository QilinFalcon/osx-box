use super::super::tests::{Game, LEVEL_COUNT};
use super::*;
use crate::memory::how_bytes_lie::PutAheadOfTime;
use crate::memory::pieces::Piece;
use graphics_layer_metal::list::BufferHandle;
use graphics_layer_metal::render_pass::TextureHandle;
use std::sync::atomic::Ordering;

const TEXTURE: usize = 0x7000;
const NUMBER: u64 = 5;

fn described(memory_address: usize) -> Described {
    let game = Game::new();
    // SAFETY: the texture lives in the game above.
    let described = unsafe { Described::of(&game.layer.places, game.texture(), None) };
    Described { memory_address, is_in_tiles: true, ..described.expect("a texture the layer has") }
}

/// The placement and the first level that are shown next.
fn next(views: &mut ViewsInPlace) -> Option<(u64, u32)> {
    match views.next_change()? {
        Change::Shows(_, view, _) => Some((view.placement, view.first_level?)),
        Change::ShowsNothing { number } => {
            assert_eq!(number, NUMBER);
            None
        }
    }
}

#[test]
fn levels_that_only_come_or_only_leave_stay_in_their_placement() {
    let mut views = ViewsInPlace::default();
    let here = described(0x4000);
    let mut written = |first_level, described| {
        views.is_written_from(TEXTURE, NUMBER, described, first_level);
        let next = next(&mut views);
        assert!(!views.has_changes());
        next
    };
    assert_eq!([4, 2, 3, 5].map(|level| written(level, here)), [Some((1, 4)), Some((1, 2)), Some((1, 3)), Some((1, 5))]);
    // Levels 2 to 4 have left: what comes there now lies in other pages.
    assert_eq!(written(3, here), Some((2, 3)));
    assert_eq!(written(2, here), Some((2, 2)));
    assert_eq!(written(3, described(0x8000)), Some((3, 3)), "other memory");
}

#[test]
fn only_what_a_view_shows_last_is_noted_and_a_texture_given_back_shows_nothing() {
    let mut views = ViewsInPlace::default();
    let here = described(0x4000);
    views.is_written_as_nothing(TEXTURE);
    assert!(!views.has_changes(), "never shown");
    views.is_written_from(TEXTURE, NUMBER, here, 4);
    views.is_written_as_nothing(TEXTURE);
    views.is_written_from(TEXTURE, NUMBER, here, 3);
    assert_eq!((next(&mut views), views.has_changes()), (Some((2, 3)), false), "after nothing all comes anew");
    views.is_written_from(TEXTURE, NUMBER, here, 2);
    views.is_given_back(TEXTURE);
    assert!(views.has_changes() && !views.has(TEXTURE));
    assert_eq!((next(&mut views), views.has_changes()), (None, false));
}

#[test]
fn a_texture_put_in_tiles_is_shown_over_the_games_pages_and_nothing_is_copied() {
    const PAGE: u64 = 3 * TILE_BYTE_COUNT;
    const PLACE: u64 = 0x7777_0000;
    let mut game = Game::in_large_memory();
    let memory = BytesOfTheGame { address: game.memory.as_ptr() as u64, byte_count: game.memory.len() as u64 };
    crate::live::memory_of_the_game::bytes_came_from_a_file(memory, Some(PutAheadOfTime::InTiles));
    game.layer.parts_to_copy = |bytes| Some(vec![Piece { bytes, buffer: BufferHandle(9), offset: PAGE }]);
    game.layer.place_in_a_section = |section, offset| (section == BufferHandle(9)).then_some(PLACE + offset);
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(3);
    let mut in_place = BroughtInPlace::default();
    in_place.one_round(&game.layer);
    let expected = PagesOfABox { level: 0, tiles: [0, 0, 1, 1], section: BufferHandle(9), first_page: 3 };
    assert_eq!(*game.host.mapped.lock().unwrap(), [(TextureHandle(1), expected)]);
    assert_eq!(game.host.textures_made.lock().unwrap()[0].mip_count, LEVEL_COUNT);
    assert!(in_place.list_the_entries_wait_for().is_some());
    game.host.finished.store(1, Ordering::Relaxed);
    in_place.one_round(&game.layer);
    assert_eq!(in_place.list_the_entries_wait_for(), None);
    assert_eq!(game.count("entries of textures over the game's pages"), 1);
    // A finer level of the tail is there already: the entry changes, nothing is mapped.
    game.view_written_from(0);
    in_place.one_round(&game.layer);
    assert_eq!(game.host.mapped.lock().unwrap().len(), 1);
    // A list of the game's is handed in and may find the texture until it has run.
    game.host.committed.store(5, Ordering::Relaxed);
    game.layer.a_view_is_written_as_nothing(game.texture());
    in_place.one_round(&game.layer);
    game.host.committed.store(9, Ordering::Relaxed);
    game.host.finished.store(4, Ordering::Relaxed);
    in_place.one_round(&game.layer);
    assert!(in_place.holds_something() && game.host.textures_gone.load(Ordering::Relaxed) == 0);
    // Those handed in later find nothing: nobody waits for them.
    game.host.finished.store(5, Ordering::Relaxed);
    in_place.one_round(&game.layer);
    assert!(!in_place.holds_something());
    crate::live::memory_of_the_game::bytes_came_from_a_file(memory, None);
    assert_eq!(game.host.textures_gone.load(Ordering::Relaxed), 1);
    assert!(game.host.stagings.lock().unwrap().is_empty() && game.host.copies.lock().unwrap().is_empty());
}

#[test]
fn a_texture_whole_from_its_view_stands_for_a_copy_once_its_pages_are_mapped() {
    let mut game = Game::in_large_memory();
    let memory = BytesOfTheGame { address: game.memory.as_ptr() as u64, byte_count: game.memory.len() as u64 };
    crate::live::memory_of_the_game::bytes_came_from_a_file(memory, Some(PutAheadOfTime::InTiles));
    game.layer.parts_to_copy = |bytes| Some(vec![Piece { bytes, buffer: BufferHandle(9), offset: 0 }]);
    game.layer.place_in_a_section = |_, offset| Some(0x5555_0000 + offset);
    game.layer.says_it_stands = |_, handle| handle == TextureHandle(1);
    let texture = game.texture();
    {
        let mut shared = game.layer.shared();
        shared.named.insert(texture.0);
        shared.whole_from_their_view.insert(texture.0);
    }
    let mut in_place = BroughtInPlace::default();
    // Not all of it is there yet.
    game.view_written_from(3);
    in_place.one_round(&game.layer);
    assert!(!game.layer.wait_until_it_stands(texture, Duration::ZERO));
    game.view_written_from(0);
    assert!(!game.layer.wait_until_it_stands(texture, Duration::ZERO));
    in_place.one_round(&game.layer);
    crate::live::memory_of_the_game::bytes_came_from_a_file(memory, None);
    // No list has run: what names it is committed behind the mapping.
    assert!(game.layer.wait_until_it_stands(texture, Duration::ZERO));
    game.layer.a_texture_is_given_back(texture);
    assert!(!game.layer.wait_until_it_stands(texture, Duration::ZERO));
}

#[test]
fn a_texture_that_is_never_put_ahead_does_not_take_the_word_said_of_the_one_before_it() {
    let game = Game::a_volume();
    let memory = BytesOfTheGame { address: game.memory.as_ptr() as u64, byte_count: game.memory.len() as u64 };
    crate::live::memory_of_the_game::bytes_came_from_a_file(memory, Some(PutAheadOfTime::InTiles));
    // SAFETY: the texture lives in the game above.
    let described = unsafe { Described::of(&game.layer.places, game.texture(), None) }.expect("a texture the layer has");
    crate::live::memory_of_the_game::bytes_came_from_a_file(memory, None);
    assert!(!described.is_in_tiles);
}
