use super::bringing::{one_round, the_device_serves};
use super::held_for_the_games_lists::HeldForTheGamesLists;
use super::notes::texture_of_the_record_with;
use super::*;
use crate::memory::how_bytes_lie::PutAheadOfTime;
use graphics_layer_metal::streamed_texture_book::MayGo;
use graphics_layer_metal::textures_over_pages::{PagesOfABox, PagesOfATexture};
use crate::resources::places::synthetic::{Object, value_of};
use crate::resources::streamed_levels::LevelsLieIn;
use crate::resources::tiled_levels::TiledMode;
use crate::resources::tiled_volume::VolumeMode;
use crate::submission::owed::CommitNumber;
use graphics_layer_metal::list::{BoxBytes, BufferHandle, Command, TextureLevel, read_list};
use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::streamed_textures_of_the_layer::{DeviceMemory, HeapHandle, MadeTexture, MadeView, Staging, TilesOfALevel};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering};

const DESCRIPTION: usize = 0x38;
const MEMORY: usize = 0x18;
const FIELDS: &[(&str, i64)] = &[
    ("texture_description", DESCRIPTION as i64),
    ("texture_description_layout_flags", 12),
    ("texture_layout_flag_of_no_mode_said", 0x8),
    ("texture_layout_flag_of_large_blocks", 0x10),
    ("texture_description_width", 0),
    ("texture_description_height", 2),
    ("texture_description_depth_or_layer_count", 4),
    ("texture_description_kind", 6),
    ("texture_description_format", 7),
    ("texture_description_mode", 8),
    ("texture_mode_left_to_the_library", -1),
    ("texture_layout_mark_of_a_mode", 0x100),
    ("texture_layout_of_large_blocks", 0x10a),
    ("texture_description_sample_mode", 9),
    ("texture_description_mip_count", 10),
    ("texture_kind_of_a_volume", 5),
    ("format_with_stencil_first", 0x33),
    ("format_with_stencil_second", 0x44),
    ("resource_kind_word", 2),
    ("resource_kind_bits", 0x380),
    ("resource_kind_bits_of_a_texture", 0x180),
    ("resource_usage", 4),
    ("resource_tracking_number", 6),
    ("resource_memory", MEMORY as i64),
    ("resource_object_of_the_host", 0x20),
    ("streamed_texture_byte_count", BYTE_COUNT as i64),
    ("buffer_element_size_word", 0x34),
    ("buffer_element_size_bits", 0xfff),
    ("texture_usage_for_the_cpu_alone", 0x40),
    ("texture_usage_bit_for_the_cpu", 11),
    ("resource_memory_kind_word", 0x10),
    ("resource_memory_kind_shift", 5),
    ("resource_memory_kind_bits", 3),
    ("resource_memory_kind_bits_in_their_place", 3 << 5),
    ("texture_memory_kinds_of_the_cpu_after_the_first", 1),
    ("resource_memory_kind_the_cpu_reads_in_its_place", 2 << 5),
    ("texture_usage_bits_for_the_gpu", 0x304),
    ("texture_flags", DESCRIPTION as i64 + 12),
    ("texture_flag_placed_at_once", 0x10),
    ("texture_flag_own_allocation", 0x8),
    ("texture_given_ready_resource", 0x20),
    ("texture_given_memory", 0x10),
    ("streamed_view_texture", 0x8),
    ("streamed_view_level_meaning_the_last", 0xf),
    ("streamed_view_order_of_the_texture", 2),
    ("streamed_texture_view", 0x28),
    ("streamed_view_record", 0x18),
];
const BYTE_COUNT: usize = 0x30;
pub(super) const LEVEL_COUNT: u32 = 7;

/// A host that makes plain textures (no tiles) and keeps what staging was filled with.
#[derive(Debug, Default)]
pub(super) struct Host {
    /// What the device says of tiles; nothing while there is no device.
    measures: Mutex<Option<(bool, u64)>>,
    pub(super) textures_made: Mutex<Vec<StreamedTextureDescription>>,
    pub(super) textures_gone: AtomicU64,
    pub(super) mapped: Mutex<Vec<(TextureHandle, PagesOfABox)>>,
    pub(super) stagings: Mutex<Vec<Vec<u8>>>,
    pub(super) committed: AtomicU64,
    /// The copies out of buffers, of every list.
    pub(super) copies: Mutex<Vec<(BoxBytes, TextureLevel)>>,
    pub(super) finished: AtomicU64,
    /// The device has no room: it gives no staging.
    gives_no_staging: std::sync::atomic::AtomicBool,
}

impl StreamedTextureMaker for Host {
    fn tile_measures(&self) -> Option<(bool, u64)> {
        *self.measures.lock().unwrap()
    }

    fn memory_of_the_device(&self) -> Option<DeviceMemory> {
        Some(DeviceMemory {
            allocated: 0,
            recommended_working_set: 16 << 30,
        })
    }

    fn texture(&self, description: StreamedTextureDescription) -> Option<MadeTexture> {
        let mut made = self.textures_made.lock().unwrap();
        made.push(description);
        Some(MadeTexture {
            handle: TextureHandle(made.len() as u64),
            first_level_in_the_tail: description.mip_count,
            tile_counts: vec![0; description.mip_count as usize],
        })
    }

    /// Of 64 by 64 in blocks of 16 bytes: all levels are the tail, in one tile.
    fn texture_over_pages(&self, description: StreamedTextureDescription) -> Option<MadeTexture> {
        let mut made = self.textures_made.lock().unwrap();
        made.push(description);
        let tile_counts = (0..description.mip_count).map(|level| u32::from(level == 0)).collect();
        Some(MadeTexture { handle: TextureHandle(made.len() as u64), first_level_in_the_tail: 0, tile_counts })
    }

    fn map_pages(&self, textures: &[PagesOfATexture]) -> Vec<bool> {
        self.mapped.lock().unwrap().extend(textures.iter().flat_map(|of| of.boxes.iter().map(|one| (of.texture, *one))));
        vec![true; textures.len()]
    }

    fn let_a_texture_go(&self, _: TextureHandle) {
        self.textures_gone.fetch_add(1, Ordering::Relaxed);
    }

    fn let_a_view_go(&self, _: TextureHandle) {}

    fn view_from(&self, texture: TextureHandle, first_level: u32) -> Option<MadeView> {
        Some(MadeView { handle: TextureHandle(1000), resource_id: texture.0 * 10 + u64::from(first_level) })
    }

    fn heap(&self, _: u32) -> Option<HeapHandle> {
        None
    }

    fn let_a_heap_go(&self, _: HeapHandle) {}

    fn change_the_tiles(&self, _: TextureHandle, _: Option<HeapHandle>, _: &[TilesOfALevel], _: &[u32]) {}

    fn staging(&self, byte_count: usize) -> Option<Staging> {
        if self.gives_no_staging.load(Ordering::Relaxed) {
            return None;
        }
        let mut stagings = self.stagings.lock().unwrap();
        stagings.push(vec![0; byte_count]);
        Some(Staging {
            buffer: BufferHandle(stagings.len() as u64),
            bytes: NonNull::new(stagings.last_mut().unwrap().as_mut_ptr()).unwrap(),
        })
    }

    fn let_a_staging_go(&self, _: BufferHandle) {}
}

impl ListOfItsOwn for Host {
    fn commit(&self, list: &RecordedList) -> Option<CommitNumber> {
        self.copies.lock().unwrap().extend(read_list(list.words(), 0).unwrap().into_iter().filter_map(|command| match command {
            Command::CopyBufferToTexture { source, target, .. } => Some((source, target)),
            _ => None,
        }));
        Some(CommitNumber(self.committed.fetch_add(1, Ordering::Relaxed) + 1))
    }

    fn finished_up_to(&self) -> CommitNumber {
        CommitNumber(self.finished.load(Ordering::Relaxed))
    }

    fn handed_in_up_to(&self) -> CommitNumber {
        CommitNumber(self.committed.load(Ordering::Relaxed))
    }
}

/// A texture of the game's of 64 by 64 with seven levels, its memory filled with bytes
/// that differ, and the layer with a host of its own.
pub(super) struct Game {
    pub(super) layer: Layer,
    pub(super) host: &'static Host,
    made: StreamedTexturesMade,
    held: HeldForTheGamesLists<MayGo>,
    texture: Object,
    pub(super) memory: Vec<u8>,
    layout: LevelLayout,
    laid_out: LaidOut,
}

impl Game {
    /// In blocks of 16 bytes.
    pub(super) fn new() -> Self {
        Self::of_format(98)
    }

    /// The same in memory of the size the game takes at once.
    pub(super) fn in_large_memory() -> Self {
        let mut game = Self::new();
        game.memory = vec![0; 0x1_0000];
        game.texture = game.texture.put(BYTE_COUNT, 0x1_0000u32).put(MEMORY, game.memory.as_ptr() as usize);
        game
    }

    /// In sga's format `format`, which the table has.
    fn of_format(format: u8) -> Self {
        Self::of(format, 1)
    }

    /// With `layer_count` layers, its memory as long as all of them.
    fn of(format: u8, layer_count: u16) -> Self {
        Self::of_kind(format, layer_count, 1)
    }

    /// A volume of 16 slices, in texels of 4 bytes.
    pub(super) fn a_volume() -> Self {
        Self::of_kind(28, 1, 16)
    }

    fn of_kind(format: u8, layer_count: u16, depth: u16) -> Self {
        let line = format_of_a_streamed_texture(crate::resources::texture::Format(format)).unwrap();
        let host: &'static Host = Box::leak(Box::default());
        let places = Places {
            textures: TexturePlaces::from_fields(value_of(FIELDS)).unwrap(),
            resources: ResourcePlaces::from_fields(value_of(FIELDS)).unwrap(),
            levels: StreamedLevelPlaces::from_fields(value_of(FIELDS)).unwrap(),
            views: StreamedViewPlaces::from_fields(value_of(FIELDS)).unwrap(),
            memories: TextureMemoryPlaces::from_fields(value_of(FIELDS)).unwrap(),
            origins: TextureOriginPlaces::from_fields(value_of(FIELDS)).unwrap(),
        };
        let laid_out = LaidOut {
            width: 64,
            height: 64,
            depth: u32::from(depth),
            level_count: LEVEL_COUNT,
            element_byte_count: line.element_byte_count,
            texels_along_an_element: line.texels_along_an_element,
            lie_in: match depth {
                1 => LevelsLieIn::Blocks(TiledMode::Blocks4KibStandard),
                _ => LevelsLieIn::DeepBlocks(VolumeMode::Blocks4Kib),
            },
        };
        let layout = LevelLayout::new(laid_out).unwrap();
        let memory: Vec<u8> = (0..layout.byte_count_to_read(0, u32::from(layer_count) - 1).unwrap())
            .map(|place| (place * 7 + place / 251) as u8)
            .collect();
        let texture = Object::new(0x50)
            .put(2, 0x180u16)
            .put(DESCRIPTION, 64u16)
            .put(DESCRIPTION + 2, 64u16)
            .put(DESCRIPTION + 4, layer_count.max(depth))
            .put(DESCRIPTION + 6, if depth > 1 { 5u8 } else { 1u8 })
            .put(DESCRIPTION + 8, 0xffu8)
            .put(BYTE_COUNT, memory.len() as u32)
            .put(DESCRIPTION + 7, format)
            .put(DESCRIPTION + 10, LEVEL_COUNT as u8)
            .put(MEMORY, memory.as_ptr() as usize);
        Self {
            layer: Layer::new(places, host, host),
            host,
            made: StreamedTexturesMade::new(64, HEAP_BYTE_COUNT),
            held: HeldForTheGamesLists::default(),
            texture,
            memory,
            layout,
            laid_out,
        }
    }

    pub(super) fn texture(&self) -> ResourceObject {
        ResourceObject(self.texture.address())
    }

    pub(super) fn view_written_from(&self, first_level: u32) {
        // SAFETY: the texture lives in this value, with its memory.
        unsafe { self.layer.a_view_is_written_from(self.texture(), first_level, true) }
    }

    /// The rows of `levels` as the layout untiles them from the memory as it is now, each
    /// level with its layers.
    fn rows(&self, levels: Range<u32>) -> Vec<u8> {
        let of = self.laid_out;
        let layer_count = (self.memory.len() as u64 / self.layout.byte_count_to_read(0, 0).unwrap()) as u32;
        let mut rows = Vec::new();
        for level in levels {
            for layer in 0..layer_count {
                let elements = (64u32 >> level).max(1).div_ceil(of.texels_along_an_element);
                let slices = (of.depth >> level).max(1);
                let mut bytes = vec![0; (elements * elements * slices * of.element_byte_count) as usize];
                self.layout.untile(level, layer, &self.memory, &mut bytes).unwrap();
                rows.extend(bytes);
            }
        }
        rows
    }

    /// The staging made as number `place` holds `rows` from its first byte on, and nothing was
    /// written behind them: a small staging is larger than what was asked.
    #[track_caller]
    fn staged(&self, place: usize, rows: &[u8]) {
        let stagings = self.host.stagings.lock().unwrap();
        let (filled, behind) = stagings[place].split_at(rows.len());
        assert!(filled == rows, "other rows than the layout untiles");
        assert!(behind.iter().all(|byte| *byte == 0), "written behind the rows");
    }

    pub(super) fn count(&self, what: &str) -> u64 {
        let report = self.layer.report();
        report.counts.iter().find(|(name, _)| *name == what).map_or(0, |(_, count)| *count)
    }
}

#[test]
fn a_texture_of_layers_is_brought_with_every_layer_of_a_level() {
    let mut game = Game::of(98, 3);
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(3);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    assert_eq!(game.host.textures_made.lock().unwrap()[0].layer_count, 3);
    game.staged(0, &game.rows(3..LEVEL_COUNT));
    assert_eq!(game.count("levels brought"), 4);
    assert_eq!(game.count("described: flat with 3 layers, sga's kind number 1"), 1);
}

#[test]
fn levels_the_device_had_no_room_for_wait_and_are_brought_when_room_is_asked_for_again() {
    let mut game = Game::new();
    game.layer.shared().named.insert(game.texture().0);
    game.host.gives_no_staging.store(true, Ordering::Relaxed);
    game.view_written_from(3);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    assert_eq!(game.count("not brought yet: the device gave no room, the note waits"), 1);
    assert_eq!(game.count("noted and waiting for room on the device"), 1);
    assert_eq!(game.count("levels brought"), 0);
    // A finer view written meanwhile waits behind it: the order of the game's words holds.
    game.view_written_from(1);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    assert_eq!(game.count("noted and waiting for room on the device"), 2);
    // Nothing was let go, so room is asked for again only after a while.
    game.host.gives_no_staging.store(false, Ordering::Relaxed);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    assert_eq!(game.count("levels brought"), 0);
    game.layer.shared().asked_for_room = Instant::now() - 2 * ASK_FOR_ROOM_AGAIN_AFTER;
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    assert_eq!(game.count("noted and waiting for room on the device"), 0);
    // The coarsest first: levels 3 to the last, then 1 and 2.
    game.staged(0, &game.rows(3..LEVEL_COUNT));
    game.staged(1, &game.rows(1..3));
}

#[test]
fn a_texture_made_where_one_stood_takes_its_place() {
    let mut game = Game::new();
    let view = Object::new(0x20);
    game.texture = std::mem::replace(&mut game.texture, Object::new(0)).put(0x28, view.address());
    for _ in 0..2 {
        // SAFETY: the texture and its view live in this test.
        unsafe {
            game.layer.a_view_is_about_to_be_built(game.texture(), view.address());
            game.layer.a_view_is_built(game.texture());
        }
        one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    }
    assert_eq!(
        game.count("A TEXTURE MADE WHERE ONE STOOD THAT NOBODY GAVE BACK: the one before is let go"),
        1
    );
    assert_eq!(game.host.textures_made.lock().unwrap().len(), 2);
}

#[test]
fn a_texture_with_its_bytes_in_memory_is_whole_when_its_view_is_built() {
    let mut game = Game::new();
    let view = Object::new(0x20);
    game.texture = std::mem::replace(&mut game.texture, Object::new(0)).put(0x28, view.address());
    // SAFETY: the texture and its view live in this test.
    let told = unsafe { game.layer.a_view_is_about_to_be_built(game.texture(), view.address()) };
    assert_eq!(
        told,
        "view built: of a texture whose bytes lie in the game's memory, whole from then on"
    );
    // The game makes the record inside its constructor; whoever asks then is answered.
    let view = view.put(0x18, 0x7700u64);
    assert!(texture_of_the_record_with(&game.layer, 0x7700).is_some());
    // SAFETY: as above.
    unsafe { game.layer.a_view_is_built(game.texture()) };
    assert_eq!(texture_of_the_record_with(&game.layer, 0x7708), None, "the building is over");
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    game.staged(0, &game.rows(0..LEVEL_COUNT));
    assert_eq!(game.count("levels brought"), u64::from(LEVEL_COUNT));
    drop(view);
}

/// A texture as the game places one: with an object and a tracking number, and no address
/// of its memory.
fn placed(game: &mut Game, view: &Object) {
    game.texture = std::mem::replace(&mut game.texture, Object::new(0))
        .put(MEMORY, 0usize)
        .put(6, 3u16)
        .put(0x20, 0x4400usize)
        .put(0x28, view.address());
}

#[test]
fn a_texture_placed_in_memory_handed_in_is_whole_from_that_memory_when_its_view_is_built() {
    let mut game = Game::new();
    let view = Object::new(0x20);
    placed(&mut game, &view);
    let given = Object::new(0x28).put(0x10, game.memory.as_ptr() as usize);
    // SAFETY: the texture, its view and what is handed in live in this test.
    let (made, told) = unsafe {
        (
            game.layer
                .a_texture_was_made(game.texture(), GivenWithATexture(given.address()), None),
            game.layer.a_view_is_about_to_be_built(game.texture(), view.address()),
        )
    };
    assert_eq!(
        made,
        Some("made: placed in memory handed in, nothing on the GPU writes it: the layer's at its view")
    );
    assert_eq!(
        told,
        "view built: of a texture whose bytes lie in the game's memory, whole from then on"
    );
    // A copy of the game's that names it before its levels are brought waits, and in vain
    // while no round runs.
    game.layer.says_it_stands = |_, _| true;
    assert!(!game.layer.wait_until_it_stands(game.texture(), Duration::from_millis(1)));
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    game.staged(0, &game.rows(0..LEVEL_COUNT));
    // Its list committed, it stands: a copy can name it, at once.
    assert!(game.layer.wait_until_it_stands(game.texture(), Duration::ZERO));
    assert_eq!(
        game.count("whole from their view and brought: said as standing, a copy can name them"),
        1
    );
    // Given back, and another made at the same address with nothing handed in: not the
    // memory of the one before, and not standing.
    game.layer.a_texture_is_given_back(game.texture());
    assert!(!game.layer.wait_until_it_stands(game.texture(), Duration::ZERO));
    // SAFETY: as above.
    let (made, told) = unsafe {
        (
            game.layer.a_texture_was_made(game.texture(), GivenWithATexture(0), None),
            game.layer.a_view_is_about_to_be_built(game.texture(), view.address()),
        )
    };
    assert!(made.is_some_and(|row| row.starts_with("MADE: PLACED IN MEMORY SGA TOOK")));
    assert_eq!(told, "view built: of a texture without memory the layer knows");
}

#[test]
fn a_texture_in_memory_sga_took_is_the_layers_where_the_device_said_it_placed_its_object() {
    let mut game = Game::new();
    let view = Object::new(0x20);
    placed(&mut game, &view);
    let memory = game.memory.as_ptr() as usize;
    let of_this_texture = PlacedByTheDevice {
        object: 0x4400,
        address: memory,
    };
    let of_another = PlacedByTheDevice {
        object: 0x4408,
        address: memory,
    };
    // SAFETY: the texture and its view live in this test.
    unsafe {
        // What the device placed last on the thread was another object: not this texture's.
        let made = game
            .layer
            .a_texture_was_made(game.texture(), GivenWithATexture(0), Some(of_another));
        assert!(made.is_some_and(|row| row.starts_with("MADE: PLACED IN MEMORY SGA TOOK")));
        assert_eq!(game.layer.placed_in(game.texture()), None);
        let made = game
            .layer
            .a_texture_was_made(game.texture(), GivenWithATexture(0), Some(of_this_texture));
        assert_eq!(
            made,
            Some("made: placed in memory sga took, where the device was asked to place it: the layer's at its view")
        );
        assert_eq!(game.layer.placed_in(game.texture()), Some(memory));
        let told = game.layer.a_view_is_about_to_be_built(game.texture(), view.address());
        assert_eq!(
            told,
            "view built: of a texture whose bytes lie in the game's memory, whole from then on"
        );
    }
}

#[test]
fn a_texture_made_where_a_placed_one_stood_forgets_the_memory_of_the_one_before() {
    let mut game = Game::new();
    let view = Object::new(0x20);
    placed(&mut game, &view);
    let given = Object::new(0x28).put(0x10, game.memory.as_ptr() as usize);
    // SAFETY: the texture and what is handed in live in this test.
    unsafe {
        game.layer
            .a_texture_was_made(game.texture(), GivenWithATexture(given.address()), None);
        assert!(game.layer.placed_in(game.texture()).is_some());
        game.layer.a_texture_was_made(game.texture(), GivenWithATexture(0), None);
    }
    assert_eq!(game.layer.placed_in(game.texture()), None);
}

#[test]
fn levels_the_cpu_may_have_written_are_brought_again_into_the_tiles_they_have() {
    let mut game = Game::new();
    assert!(!game.layer.the_cpu_may_have_written(game.texture()), "not a texture of the layer's");
    game.layer.shared().named.insert(game.texture().0);
    assert!(game.layer.the_cpu_may_have_written(game.texture()), "named, nothing brought yet");
    game.view_written_from(2);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    assert_eq!(game.host.textures_made.lock().unwrap().len(), 1);
    assert!(game.layer.the_cpu_may_have_written(game.texture()));
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    // The same texture, the same levels, read from the game's memory a second time.
    assert_eq!(game.host.textures_made.lock().unwrap().len(), 1);
    assert_eq!(game.host.stagings.lock().unwrap().len(), 2);
    game.staged(1, &game.rows(2..LEVEL_COUNT));
}

#[test]
fn a_view_built_of_another_texture_is_not_the_layers() {
    let game = Game::new();
    let view = Object::new(0x20);
    // Not the view the texture keeps.
    // SAFETY: the texture lives in this test.
    assert_eq!(
        unsafe { game.layer.a_view_is_about_to_be_built(game.texture(), view.address()) },
        "view built: not the view the texture keeps, of a texture the layer has none for"
    );
    // Of a texture the layer has: the row in capitals, for its record is nobody's.
    game.layer.shared().named.insert(game.texture().0);
    // SAFETY: as above.
    assert_eq!(
        unsafe { game.layer.a_view_is_about_to_be_built(game.texture(), view.address()) },
        "VIEW BUILT: NOT THE VIEW THE TEXTURE KEEPS, OF A STREAMED TEXTURE OF THE LAYER'S: its record is nobody's"
    );
    let mut written = Game::new();
    let view = Object::new(0x20);
    // The GPU writes it: a bit of the usage word says so.
    written.texture = std::mem::replace(&mut written.texture, Object::new(0))
        .put(0x28, view.address())
        .put(4, 0x40u16);
    // SAFETY: as above.
    assert_eq!(
        unsafe { written.layer.a_view_is_about_to_be_built(written.texture(), view.address()) },
        "view built: of a texture the GPU writes"
    );
    assert_eq!(written.count("noted and not brought yet"), 0);
}

#[test]
fn a_volume_is_brought_with_every_slice_of_a_level() {
    let mut game = Game::a_volume();
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(0);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    let made = game.host.textures_made.lock().unwrap()[0];
    assert_eq!((made.pixel_format_metal_number, made.depth, made.layer_count), (70, 16, 1));
    game.staged(0, &game.rows(0..LEVEL_COUNT));
    assert_eq!(game.count("levels brought"), u64::from(LEVEL_COUNT));
}

#[test]
fn a_layer_past_the_bytes_the_game_counts_is_not_read() {
    let mut game = Game::of(98, 3);
    let one_layer = game.layout.byte_count_to_read(0, 0).unwrap() as u32;
    game.texture = std::mem::replace(&mut game.texture, Object::new(0)).put(BYTE_COUNT, 2 * one_layer);
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(3);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    assert_eq!(
        game.count("NOT BROUGHT: A LAYER THAT LIES PAST THE BYTES THE GAME COUNTS FOR THE TEXTURE"),
        1
    );
}

#[test]
fn a_level_past_the_bytes_the_game_counts_is_not_read() {
    let mut game = Game::of_format(98);
    let without_the_largest = game.layout.byte_count_to_read(1, 0).unwrap() as u32;
    assert!(u64::from(without_the_largest) < game.layout.byte_count_to_read(0, 0).unwrap());
    game.texture = std::mem::replace(&mut game.texture, Object::new(0)).put(BYTE_COUNT, without_the_largest);
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(0);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    let not_read = "NOT BROUGHT: A LEVEL THAT LIES PAST THE BYTES THE GAME COUNTS FOR THE TEXTURE";
    assert_eq!(game.count(not_read), 1);
}

#[test]
fn a_texture_nothing_named_is_not_the_layers() {
    let mut game = Game::new();
    game.view_written_from(3);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    assert_eq!(game.count("made"), 0);
    assert!(game.host.textures_made.lock().unwrap().is_empty());
}

#[test]
fn a_view_written_is_noted_in_the_call_and_brought_by_the_round() {
    let mut game = Game::new();
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(3);
    assert_eq!(game.count("noted and not brought yet"), 1);
    assert!(
        game.host.textures_made.lock().unwrap().is_empty(),
        "nothing of the device in the game's call"
    );
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    assert_eq!(
        *game.host.textures_made.lock().unwrap(),
        vec![StreamedTextureDescription {
            pixel_format_metal_number: 152,
            width: 64,
            height: 64,
            mip_count: LEVEL_COUNT,
            layer_count: 1,
            depth: 1,
        }]
    );
    game.staged(0, &game.rows(3..LEVEL_COUNT));
    assert_eq!(game.count("lists committed"), 1);
    assert_eq!(game.count("levels brought"), 4);
}

#[test]
fn what_is_noted_before_the_host_has_its_device_waits_and_a_device_that_lacks_ends_it() {
    let game = Game::new();
    game.layer.shared().named.insert(game.texture().0);
    assert_eq!(the_device_serves(&game.layer), None, "nothing noted: the device is not asked");
    game.view_written_from(3);
    assert_eq!(the_device_serves(&game.layer), None);
    assert_eq!(
        game.count("noted and not brought yet"),
        1,
        "no device yet is not a device that cannot"
    );
    *game.host.measures.lock().unwrap() = Some((true, 16 << 10));
    assert_eq!(the_device_serves(&game.layer), Some(true));
    assert_eq!(game.count("noted and not brought yet"), 1);
    *game.host.measures.lock().unwrap() = Some((false, 16 << 10));
    assert_eq!(the_device_serves(&game.layer), Some(false));
    game.view_written_from(2);
    assert_eq!(game.count("noted and not brought yet"), 0);
    assert_eq!(
        game.count("ENDED, VIEWS NOT NOTED: THE DEVICE GIVES NO PAGES OF A HEAP TO A TEXTURE"),
        2
    );
}

#[test]
fn a_flat_texture_of_each_element_size_is_brought_as_the_layout_untiles_it() {
    // A8, R16 float, RGBA8, RGBA16 float, BC1 and BC7: elements of 1, 2, 4, 8, 8 and 16 bytes.
    for (format, metal_number, bytes_of_level_0) in [
        (65u8, 1u64, 64 * 64),
        (54, 25, 64 * 64 * 2),
        (28, 70, 64 * 64 * 4),
        (10, 115, 64 * 64 * 8),
        (71, 130, 16 * 16 * 8),
        (98, 152, 16 * 16 * 16),
    ] {
        let mut game = Game::of_format(format);
        game.layer.shared().named.insert(game.texture().0);
        game.view_written_from(0);
        one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
        assert_eq!(game.host.textures_made.lock().unwrap()[0].pixel_format_metal_number, metal_number);
        game.staged(0, &game.rows(0..LEVEL_COUNT));
        assert_eq!(game.rows(0..1).len(), bytes_of_level_0, "sga's format {format}");
        assert_eq!(game.count("levels brought"), u64::from(LEVEL_COUNT));
    }
}

#[test]
fn levels_noted_are_read_before_the_game_changes_the_memory() {
    let mut game = Game::new();
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(1);
    let rows_before = game.rows(1..LEVEL_COUNT);
    // SAFETY: the texture lives in this value, with its memory as the view found it.
    unsafe { game.layer.the_memory_of_a_texture_is_about_to_change(game.texture()) };
    game.memory.fill(0);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    game.staged(0, &rows_before);
    assert_eq!(
        game.count("untiled inside the game's call: the game came back for the texture first"),
        1
    );
}

#[test]
fn levels_noted_are_read_before_the_game_takes_their_memory_away_with_the_texture_not_given_back() {
    let mut game = Game::new();
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(1);
    let rows_before = game.rows(1..LEVEL_COUNT);
    let first = game.memory.as_ptr() as usize;
    let read = first + game.layout.byte_count_to_read(1, 0).unwrap() as usize;
    let untiled = "untiled inside the game's call: the game came back for the texture first";
    // What lies behind the levels noted is not read, so it goes without them.
    game.layer.memory_is_taken_away(&(read..first + game.memory.len()));
    assert_eq!(game.count(untiled), 0);
    game.layer.memory_is_taken_away(&(read - 1..read));
    assert_eq!(game.count(untiled), 1);
    game.memory.fill(0);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    game.staged(0, &rows_before);
}

#[test]
fn memory_being_read_is_not_taken_away_before_the_read_has_ended() {
    let game = Game::new();
    let layer = &game.layer;
    let bytes = 0x1000..0x3000;
    layer.shared().being_read.push(BeingRead {
        games_texture: 7,
        bytes: bytes.clone(),
        by: ReadBy::AThread,
    });
    layer.memory_is_taken_away(&(0x3000..0x4000));
    let (say, said) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            layer.memory_is_taken_away(&(0x2000..0x9000));
            say.send(()).unwrap();
        });
        assert!(said.recv_timeout(Duration::from_millis(50)).is_err(), "the read goes on");
        layer.has_read(7);
        assert_eq!(said.recv_timeout(Duration::from_secs(5)), Ok(()));
    });
}

#[test]
fn levels_in_rows_are_copied_out_of_the_games_pages_which_stay_until_the_list_has_run() {
    let mut game = Game::new();
    let memory = BytesOfTheGame { address: game.memory.as_ptr() as u64, byte_count: game.memory.len() as u64 };
    super::super::memory_of_the_game::bytes_came_from_a_file(memory, Some(PutAheadOfTime::InRows));
    game.layer.parts_to_copy = |bytes| Some(vec![Piece { bytes, buffer: BufferHandle(9), offset: bytes.address }]);
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(3);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    super::super::memory_of_the_game::bytes_came_from_a_file(memory, None);
    assert!(game.host.stagings.lock().unwrap().is_empty(), "the processor copies nothing");
    let LevelLayout::Blocks(tiled) = &game.layout else { panic!("laid out in blocks") };
    let expected: Vec<(u32, u64)> = (3..LEVEL_COUNT)
        .map(|level| (level, memory.address + tiled.byte_offset_in_rows(level).unwrap()))
        .collect();
    let copied: Vec<(u32, u64)> = (game.host.copies.lock().unwrap().iter())
        .map(|(source, target)| (target.mip_level, source.bytes.first_byte))
        .collect();
    assert_eq!(copied, expected);

    let layer = &game.layer;
    let bytes = memory.address as usize..memory.address as usize + 1;
    let (say, said) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            layer.memory_is_taken_away(&bytes);
            say.send(()).unwrap();
        });
        assert!(said.recv_timeout(Duration::from_millis(50)).is_err(), "the list has not run");
        game.host.finished.store(1, Ordering::Relaxed);
        assert_eq!(said.recv_timeout(Duration::from_secs(5)), Ok(()));
    });
    assert_eq!(game.count("the game's call waited: the GPU had not yet copied its texture"), 1);
}

#[test]
fn a_texture_given_back_before_it_was_brought_is_never_made() {
    let mut game = Game::new();
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(2);
    game.layer.a_texture_is_given_back(game.texture());
    one_round(&game.layer, &mut game.made, &mut game.held, &hands().expect("threads"));
    assert!(game.host.textures_made.lock().unwrap().is_empty());
    assert_eq!(game.count("noted and not brought yet"), 0);
    assert_eq!((game.count("made"), game.count("ended after its last list")), (1, 1));
}

#[test]
fn a_small_texture_given_back_is_the_next_alike_once_its_list_has_run() {
    let mut game = Game::new();
    let hands = hands().expect("threads");
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(0);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands);
    game.layer.a_texture_is_given_back(game.texture());
    game.host.finished.store(1, Ordering::Relaxed);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands);
    assert_eq!(game.count("textures kept for the next alike now"), 1);

    // Made again at the same place with other bytes: the same texture of the device, the
    // same staging, the new rows.
    game.memory.fill(9);
    game.layer.shared().named.insert(game.texture().0);
    game.view_written_from(0);
    one_round(&game.layer, &mut game.made, &mut game.held, &hands);
    assert_eq!(game.host.textures_made.lock().unwrap().len(), 1);
    assert_eq!(game.host.stagings.lock().unwrap().len(), 1);
    game.staged(0, &game.rows(0..LEVEL_COUNT));
    assert_eq!(game.host.textures_gone.load(Ordering::Relaxed), 0);
    assert_eq!(game.host.committed.load(Ordering::Relaxed), 2);
}
