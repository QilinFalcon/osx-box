//! What the reading of a context's barrier block needs from the real game: its layout.
//! Ignored by default: see `common` for what they need.

mod common;

use common::real_game;
use graphics_layer::discovery::{Discovery, discover};
use graphics_layer::image::{Image, Layout};
use graphics_layer::reading::barrier_block::BarrierBlockLayout;
use graphics_layer::sga::ContextKind;

fn field(discovery: &Discovery, name: &str) -> i64 {
    *discovery
        .fields
        .get(name)
        .unwrap_or_else(|| panic!("{name} is not described"))
        .as_ref()
        .unwrap_or_else(|reason| panic!("{name} was not read: {reason:?}"))
}

fn known_field(known: &graphics_layer::authoring::KnownBuild, name: &str) -> i64 {
    known.fields.iter().find(|(field, _)| field == name).expect("a known field").1
}

#[test]
#[ignore = "needs the game exe"]
fn the_barrier_block_of_both_context_kinds_is_laid_out_by_discovery() {
    let game = real_game();
    let image = Image::parse(&game.file_bytes, Layout::File, None).unwrap();
    let discovery = discover(&image, &game.description);
    for kind in ContextKind::ALL {
        let layout = BarrierBlockLayout::from_fields(|name| discovery.fields.get(&kind.name_of_its_own(name))?.as_ref().ok().copied());
        assert!(layout.is_ok(), "{kind:?}: {layout:?}");
    }
    assert_eq!(
        field(&discovery, "shared_buffer_object"),
        field(&discovery, "async_shared_buffer_object")
    );
}

#[test]
#[ignore = "needs the game exe"]
fn the_block_fields_read_from_code_agree_with_the_context_fields_mapped_by_hand() {
    let game = real_game();
    let image = Image::parse(&game.file_bytes, Layout::File, None).unwrap();
    let discovery = discover(&image, &game.description);
    let block = field(&discovery, "barrier_block");
    // The hand-made key counts from the start of the graphics context.
    assert_eq!(
        block + field(&discovery, "barrier_block_groups"),
        known_field(&game.known, "barrier_groups")
    );
    assert_eq!(
        block + field(&discovery, "barrier_block_group_count"),
        known_field(&game.known, "barrier_group_count")
    );
    assert_eq!(
        block + field(&discovery, "barrier_block_pending_shared_record"),
        known_field(&game.known, "global_barrier")
    );
}
