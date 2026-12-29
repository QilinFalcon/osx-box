//! The road of a streamed texture of the layer on the GPU, from tiled bytes to texels, driven
//! by the layer's own code (`graphics_layer_metal::streamed_textures_of_the_layer`) with the test's
//! host as the maker: the first view makes the texture and brings its coarse levels, a finer
//! view brings the finer ones alone, the levels are untiled
//! (`graphics_layer::resources::tiled_levels`) straight into staging, get tiles in one change a
//! texture and are copied by a list of the layer's; they are read back and held against the
//! rows the test began with; then the view goes back and the levels leave, the texture is
//! given back and its heap ends.
//!
//! The tiled bytes are made by the test: rows of made-up bytes are put where the layout says
//! each element lies. The layout is asked by untiling a memory of numbered elements, so this
//! test says nothing of whether the layout is the console's (the tests of `tiled_levels` and
//! the comparison with the host's texture in the game are for that); it shows that levels,
//! places in staging, tiles and copies fit together.
//!
//! Safety of the GPU work: one process, one test, its own device. Twelve textures of 1024 by 1024
//! and one of 32 by 32, one after the other, with heaps of 64 tiles (1 MiB at the page size
//! of the layer) and stagings of a few MiB that go when their list has run. Every command
//! buffer is waited for before the next is sent; one the GPU does not finish in
//! `STEP_TIMEOUT_MILLISECONDS` ends the process (status 70). No more than
//! `MOST_COMMAND_BUFFERS` are sent; no loop without an end.
//!   cargo test --offline --release --features gpu-tests --test gpu_streamed_levels -- --nocapture
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

use graphics_layer::resources::tiled_levels::{TiledDescription, TiledLayout, TiledMode};
use graphics_layer_metal::list::{Barrier, BarrierScope, BoxBytes, BufferBytes, BufferHandle, Command, ListRecorder, RecordedList, TextureLevel};
use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::stages::{Stages, Visibility};
use graphics_layer_metal::streamed_texture::{STREAMED_TEXTURE_PAGE_SIZE, StreamedTextureDescription, what_the_device_lacks};
use graphics_layer_metal::streamed_texture_book::{ListNumber, WholeTexture};
use graphics_layer_metal::streamed_textures_of_the_layer::{
    HeapHandle, ListsOfTheLayer, MadeTexture, Round, RowsOfALevel, Staging, StreamedTextureMaker, StreamedTexturesMade,
    StreamedTexturesSaid, TilesOfALevel, ToBring,
};
use graphics_layer_metal::textures_over_pages::PagesOfATexture;
use std::cell::Cell;
use std::ffi::c_void;
use std::ops::Range;
use std::ptr::NonNull;

const STEP_TIMEOUT_MILLISECONDS: u32 = 3_000;
const MOST_COMMAND_BUFFERS: u32 = 120;
const TILES_IN_A_HEAP: u32 = 64;
const CAP_BYTE_COUNT: u64 = 64 << 20;
const STATUS_MADE: u32 = 0;
const LIST_OK: u32 = 0;
/// Metal's numbers of the formats, with the bytes of an element and the texels along it.
/// Texels of 1, 2, 4 and 8 bytes (A8, R16 float, RGBA8, RGBA16 float) and blocks of 8 and 16 (BC1, BC7).
const FORMATS: [(u64, u32, u32); 6] = [(1, 1, 1), (25, 2, 1), (70, 4, 1), (115, 8, 1), (130, 8, 4), (152, 16, 4)];

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Measures {
    gives_pages_of_a_heap: u64,
    tile_byte_count: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Texture {
    handle: u64,
    status: u32,
    is_sparse: u32,
    tile_width: u32,
    tile_height: u32,
    first_level_in_the_tail: u32,
    tail_tile_count: u32,
    sparse_tier: u32,
    unused_padding: u32,
    allocated_byte_count: u64,
}

unsafe extern "C" {
    fn graphics_layer_streamed_host_create(step_timeout_milliseconds: u32) -> *mut c_void;
    fn graphics_layer_streamed_host_destroy(host: *mut c_void);
    fn graphics_layer_streamed_host_command_buffers_sent(host: *const c_void) -> u32;
    fn graphics_layer_streamed_host_measures(host: *mut c_void, page_kibibyte_count: u32) -> Measures;
    fn graphics_layer_streamed_host_heap(host: *mut c_void, tile_count: u32, page_kibibyte_count: u32) -> u64;
    fn graphics_layer_streamed_host_let_a_heap_go(host: *mut c_void, heap: u64);
    fn graphics_layer_streamed_host_allocated_byte_count(host: *mut c_void) -> u64;
    fn graphics_layer_streamed_host_texture(host: *mut c_void, words: *const u64, page_kibibyte_count: u32) -> Texture;
    fn graphics_layer_streamed_host_let_a_texture_go(host: *mut c_void, texture: u64);
    fn graphics_layer_streamed_host_tile_count_of_a_level(host: *mut c_void, texture: u64, level: u32) -> u32;
    fn graphics_layer_streamed_host_change_the_tiles(
        host: *mut c_void,
        texture: u64,
        heap: u64,
        gives: *const u32,
        give_count: u32,
        taken_levels: *const u32,
        take_count: u32,
    ) -> u32;
    fn graphics_layer_streamed_host_staging(host: *mut c_void, byte_count: u64, bytes: *mut *mut u8) -> u64;
    fn graphics_layer_streamed_host_let_a_staging_go(host: *mut c_void, staging: u64);
    fn graphics_layer_streamed_host_commit_a_list(host: *mut c_void, words: *const u64, word_count: u64) -> u32;
}

/// The native host as the maker of the layer's streamed textures. Every call is to a host
/// that lives as long as this value. A list it commits is waited for, so every list it has
/// numbered has run.
#[derive(Debug)]
struct Host {
    native: *mut c_void,
    lists_committed: Cell<u64>,
    /// The texture made last, for the test's reading back.
    newest_texture: Cell<TextureHandle>,
}

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: the host this value made, not used afterwards.
        unsafe { graphics_layer_streamed_host_destroy(self.native) }
    }
}

impl Host {
    fn sent(&self) -> u32 {
        // SAFETY: a live host.
        unsafe { graphics_layer_streamed_host_command_buffers_sent(self.native) }
    }

    fn allocated_byte_count(&self) -> u64 {
        // SAFETY: a live host.
        unsafe { graphics_layer_streamed_host_allocated_byte_count(self.native) }
    }
}

impl StreamedTextureMaker for Host {
    /// This test shows no view: it reads the levels themselves.
    fn view_from(&self, _: TextureHandle, _: u32) -> Option<graphics_layer_metal::streamed_textures_of_the_layer::MadeView> {
        None
    }

    fn tile_measures(&self) -> Option<(bool, u64)> {
        // SAFETY: a live host.
        let measures = unsafe { graphics_layer_streamed_host_measures(self.native, STREAMED_TEXTURE_PAGE_SIZE.kibibyte_count()) };
        Some((measures.gives_pages_of_a_heap != 0, measures.tile_byte_count))
    }

    fn texture(&self, description: StreamedTextureDescription) -> Option<MadeTexture> {
        let words = description.words();
        // SAFETY: a live host and the words of a description, as many as the native side reads.
        let texture = unsafe { graphics_layer_streamed_host_texture(self.native, words.as_ptr(), STREAMED_TEXTURE_PAGE_SIZE.kibibyte_count()) };
        println!("{description:?} made as {texture:?}");
        self.newest_texture.set(TextureHandle(texture.handle));
        (texture.status == STATUS_MADE).then(|| MadeTexture {
            handle: TextureHandle(texture.handle),
            first_level_in_the_tail: if texture.is_sparse != 0 {
                texture.first_level_in_the_tail
            } else {
                description.mip_count
            },
            tile_counts: (0..description.mip_count)
                // SAFETY: a live host and a texture it made.
                .map(|level| unsafe { graphics_layer_streamed_host_tile_count_of_a_level(self.native, texture.handle, level) })
                .collect(),
        })
    }

    fn texture_over_pages(&self, _: StreamedTextureDescription) -> Option<MadeTexture> {
        None
    }

    fn map_pages(&self, textures: &[PagesOfATexture]) -> Vec<bool> {
        vec![false; textures.len()]
    }

    fn let_a_texture_go(&self, texture: TextureHandle) {
        // SAFETY: a live host; a handle it does not know changes nothing.
        unsafe { graphics_layer_streamed_host_let_a_texture_go(self.native, texture.0) }
    }

    fn heap(&self, tile_count: u32) -> Option<HeapHandle> {
        // SAFETY: a live host.
        let heap = unsafe { graphics_layer_streamed_host_heap(self.native, tile_count, STREAMED_TEXTURE_PAGE_SIZE.kibibyte_count()) };
        (heap != 0).then_some(HeapHandle(heap))
    }

    fn let_a_heap_go(&self, heap: HeapHandle) {
        // SAFETY: as above.
        unsafe { graphics_layer_streamed_host_let_a_heap_go(self.native, heap.0) }
    }

    fn change_the_tiles(&self, texture: TextureHandle, heap: Option<HeapHandle>, gives: &[TilesOfALevel], taken_levels: &[u32]) {
        let pairs: Vec<u32> = gives.iter().flat_map(|give| [give.level, give.first_tile]).collect();
        // SAFETY: a live host; as many words behind each pointer as the counts say.
        let changed = unsafe {
            graphics_layer_streamed_host_change_the_tiles(
                self.native,
                texture.0,
                heap.map_or(0, |heap| heap.0),
                pairs.as_ptr(),
                gives.len() as u32,
                taken_levels.as_ptr(),
                taken_levels.len() as u32,
            )
        };
        assert_eq!(changed as usize, gives.len() + taken_levels.len(), "every level asked changes");
    }

    fn staging(&self, byte_count: usize) -> Option<Staging> {
        let mut bytes = std::ptr::null_mut();
        // SAFETY: a live host and a place for the address.
        let buffer = unsafe { graphics_layer_streamed_host_staging(self.native, byte_count as u64, &mut bytes) };
        Some(Staging {
            buffer: BufferHandle(buffer),
            bytes: NonNull::new(bytes)?,
        })
    }

    fn let_a_staging_go(&self, staging: BufferHandle) {
        // SAFETY: a live host; a handle it does not know changes nothing.
        unsafe { graphics_layer_streamed_host_let_a_staging_go(self.native, staging.0) }
    }
}

impl ListsOfTheLayer for Host {
    fn commit(&self, list: &RecordedList) -> Option<ListNumber> {
        assert!(self.sent() < MOST_COMMAND_BUFFERS, "the test stays inside its bound");
        // SAFETY: a live host and the words of a list.
        let status = unsafe { graphics_layer_streamed_host_commit_a_list(self.native, list.words().as_ptr(), list.words().len() as u64) };
        assert_eq!(status, LIST_OK, "the list is encoded and the GPU reports no error");
        self.lists_committed.set(self.lists_committed.get() + 1);
        Some(ListNumber(self.lists_committed.get()))
    }

    fn finished_up_to(&self) -> ListNumber {
        ListNumber(self.lists_committed.get())
    }
}

/// Made-up bytes that differ from place to place and from seed to seed.
fn made_up(seed: u32, byte_count: usize) -> Vec<u8> {
    (0..byte_count as u32)
        .map(|place| {
            let value = place.wrapping_mul(2_654_435_761).wrapping_add(seed.wrapping_mul(40_503));
            ((value ^ value >> 15).wrapping_mul(2_246_822_519) >> 24) as u8
        })
        .collect()
}

/// The memory of a texture as the game would hold it: `rows` of each level put where the
/// layout says each element lies.
fn tiled(layout: &TiledLayout, rows: &[Vec<u8>]) -> Vec<u8> {
    let element = layout.description().element_byte_count as usize;
    let mut memory = vec![0u8; layout.byte_count() as usize];
    for (level, rows) in rows.iter().enumerate() {
        let places = places_of_the_elements(layout, level as u32, rows.len());
        for (from, place) in rows.chunks_exact(element).zip(places) {
            let at = place * element;
            memory[at..at + element].copy_from_slice(from);
        }
    }
    memory
}

/// Which element of the memory each element of a level's rows is. An element may be smaller than
/// its number, so the number goes through the layout in parts of an element's size.
fn places_of_the_elements(layout: &TiledLayout, level: u32, row_byte_count: usize) -> Vec<usize> {
    let element = layout.description().element_byte_count as usize;
    let mut places = vec![0usize; row_byte_count / element];
    for first_byte in (0..size_of::<u32>()).step_by(element) {
        let part = first_byte..(first_byte + element).min(size_of::<u32>());
        let mut numbered = vec![0u8; layout.byte_count() as usize];
        for (number, bytes) in numbered.chunks_exact_mut(element).enumerate() {
            bytes[..part.len()].copy_from_slice(&(number as u32).to_le_bytes()[part.clone()]);
        }
        let mut parts = vec![0u8; row_byte_count];
        layout.untile_level(level, &numbered, &mut parts).expect("a level of the layout");
        for (place, bytes) in places.iter_mut().zip(parts.chunks_exact(element)) {
            let mut number = [0u8; size_of::<u32>()];
            number[part.clone()].copy_from_slice(&bytes[..part.len()]);
            *place |= u32::from_le_bytes(number) as usize;
        }
    }
    places
}

/// A texture of the game's, as the test stands in for it.
struct GamesTexture {
    address: u64,
    description: StreamedTextureDescription,
    layout: TiledLayout,
    /// What each level holds, in rows.
    rows: Vec<Vec<u8>>,
    /// The same as the game would hold it.
    memory: Vec<u8>,
}

impl GamesTexture {
    fn new(address: u64, tiled_as: TiledDescription, pixel_format_metal_number: u64) -> Self {
        let layout = TiledLayout::new(tiled_as).expect("laid out");
        let rows: Vec<Vec<u8>> = (0..tiled_as.level_count)
            .map(|level| {
                let of = layout.level(level).expect("a level");
                made_up(
                    address as u32 * 31 + level,
                    (of.width * of.height * tiled_as.element_byte_count) as usize,
                )
            })
            .collect();
        Self {
            address,
            description: StreamedTextureDescription {
                pixel_format_metal_number,
                width: tiled_as.width,
                height: tiled_as.height,
                mip_count: tiled_as.level_count,
                layer_count: 1,
                depth: 1,
            },
            memory: tiled(&layout, &rows),
            layout,
            rows,
        }
    }

    fn whole(&self) -> WholeTexture {
        WholeTexture {
            level_count: self.description.mip_count,
            byte_count: self.layout.byte_count(),
        }
    }

    fn rows_of(&self, levels: Range<u32>) -> Vec<RowsOfALevel> {
        levels
            .map(|level| {
                let of = self.layout.level(level).expect("a level");
                RowsOfALevel {
                    level,
                    layer: 0,
                    size: [(self.description.width >> level).max(1), (self.description.height >> level).max(1)],
                    row_byte_count: of.width * self.layout.description().element_byte_count,
                    row_count: of.height,
                }
            })
            .collect()
    }
}

struct Road<'host> {
    host: &'host Host,
    said: StreamedTexturesSaid,
    made: StreamedTexturesMade,
}

impl Road<'_> {
    /// One round: the levels untiled into staging, given tiles, copied by one list.
    fn bring(&mut self, texture: &GamesTexture, to_bring: &ToBring) {
        let mut round = Round::default();
        let rows = texture.rows_of(to_bring.levels.clone());
        self.made
            .bring(self.host, &mut round, to_bring, texture.description, &rows, |level, staging| {
                texture
                    .layout
                    .untile_level(level.level, &texture.memory, staging)
                    .expect("the level is untiled into staging")
            });
        if let Some(written) = self.made.commit(self.host, self.host, round) {
            self.said.written(&written);
        }
    }

    /// What the lists that have run were the last to use goes.
    fn lists_have_run(&mut self) {
        let finished = self.host.finished_up_to();
        let may_go = self.said.lists_have_run(finished);
        if let Some(written) = self.made.let_go(self.host, self.host, finished, may_go) {
            self.said.written(&written);
        }
    }

    /// Reads the levels back by a list of the test's and holds them against the rows.
    fn holds(&self, texture: &GamesTexture, handle: TextureHandle, levels: Range<u32>) {
        let rows = texture.rows_of(levels.clone());
        let byte_count: usize = rows.iter().map(RowsOfALevel::byte_count).sum();
        let staging = self.host.staging(byte_count).expect("the device gives staging");
        let mut list = ListRecorder::new();
        list.record(Command::Barrier(Barrier {
            scope: BarrierScope::QueueToEncoder,
            after_stages: Stages::RESOURCE_STATE,
            before_stages: Stages::BLIT,
            visibility: Visibility::Device,
        }));
        let mut first_byte = 0;
        for level in &rows {
            list.record(Command::CopyTextureToBuffer {
                source: TextureLevel {
                    texture: handle,
                    slice: 0,
                    mip_level: level.level,
                },
                source_origin: [0, 0, 0],
                size: [level.size[0], level.size[1], 1],
                target: BoxBytes {
                    bytes: BufferBytes {
                        buffer: staging.buffer,
                        first_byte: first_byte as u64,
                    },
                    row_byte_count: level.row_byte_count,
                    image_byte_count: level.byte_count() as u32,
                },
            });
            first_byte += level.byte_count();
        }
        self.host.commit(&list.finish());
        // SAFETY: the staging asked for above, of `byte_count` bytes, let go below; the list
        // that wrote it was waited for.
        let read = unsafe { std::slice::from_raw_parts(staging.bytes.as_ptr(), byte_count) };
        let expected = levels.clone().flat_map(|level| texture.rows[level as usize].iter());
        let different = read.iter().zip(expected).filter(|(read, expected)| read != expected).count();
        self.host.let_a_staging_go(staging.buffer);
        assert_eq!(different, 0, "levels {levels:?} of {:?} hold the rows", texture.description);
    }

    fn count(&self, what: &str) -> u64 {
        let counts: Vec<_> = self.said.counts().into_iter().chain(self.made.counts()).collect();
        counts.iter().find(|(name, _)| *name == what).map_or(0, |(_, count)| *count)
    }

    /// One texture from its first view written to its end.
    fn one_texture(&mut self, texture: &GamesTexture) {
        let level_count = texture.description.mip_count;
        let coarse = level_count.saturating_sub(5);
        let fine = coarse.saturating_sub(4);
        let made_before = self.host.newest_texture.get();

        // The first view written: the texture is made, the coarse levels are brought.
        let first = self
            .said
            .view_written_from(texture.address, coarse, || texture.whole())
            .expect("the first view brings");
        assert!(first.made_now && first.levels == (coarse..level_count));
        self.bring(texture, &first);
        let handle = self.host.newest_texture.get();
        assert_ne!(handle, made_before, "the texture was made");
        self.holds(texture, handle, coarse..level_count);

        // Finer levels arrive: only they are brought; the ones held stay as they are.
        let finer = self
            .said
            .view_written_from(texture.address, fine, || texture.whole())
            .expect("a finer view brings");
        assert!(!finer.made_now && finer.levels == (fine..coarse));
        self.bring(texture, &finer);
        self.holds(texture, handle, fine..level_count);

        // The view goes back: the finer levels lose their tiles, the coarse ones hold.
        assert_eq!(self.said.view_written_from(texture.address, coarse, || texture.whole()), None);
        self.lists_have_run();
        self.holds(texture, handle, coarse..level_count);

        // Given back: the last tiles go, and behind that change the heap and the texture.
        self.said.given_back(texture.address);
        self.lists_have_run();
        self.lists_have_run();
        assert_eq!(self.count("textures of the device now"), 0);
        assert_eq!(self.count("heaps now"), 0);
        assert_eq!(self.count("going when a list has run: stagings, heaps, textures"), 0);
    }
}

#[test]
fn levels_go_from_tiled_bytes_into_a_texture_of_the_layer_and_leave_it_again() {
    // SAFETY: the host is created once and lives to the end of the test.
    let native = unsafe { graphics_layer_streamed_host_create(STEP_TIMEOUT_MILLISECONDS) };
    if native.is_null() {
        println!("no Metal 4 device here: nothing was run");
        return;
    }
    let host = Host {
        native,
        lists_committed: Cell::new(0),
        newest_texture: Cell::new(TextureHandle(0)),
    };
    let (gives_pages_of_a_heap, tile_byte_count) = host.tile_measures().expect("the test's host has its device");
    println!("the device at the layer's page size: pages of a heap {gives_pages_of_a_heap}, a tile of {tile_byte_count} bytes");
    if let Some(lacks) = what_the_device_lacks(gives_pages_of_a_heap, tile_byte_count) {
        println!("the device lacks {lacks:?}: nothing was run");
        return;
    }
    let allocated_before = host.allocated_byte_count();
    let mut road = Road {
        host: &host,
        said: StreamedTexturesSaid::new(CAP_BYTE_COUNT),
        made: StreamedTexturesMade::new(TILES_IN_A_HEAP),
    };
    let mut address = 0x1000;
    for (pixel_format, element_byte_count, texels_along_an_element) in FORMATS {
        for mode in [TiledMode::Blocks4KibStandard, TiledMode::Blocks64KibDisplay] {
            let tiled_as = TiledDescription {
                width: 1024,
                height: 1024,
                level_count: 11,
                element_byte_count,
                texels_along_an_element,
                mode,
            };
            // The same address every second time: a texture where one was given back.
            road.one_texture(&GamesTexture::new(address, tiled_as, pixel_format));
            address += 0x1000 * u64::from(mode == TiledMode::Blocks64KibDisplay);
        }
    }
    // A texture no larger than a tile: plain, no tiles, the same road.
    let small = TiledDescription {
        width: 32,
        height: 32,
        level_count: 6,
        element_byte_count: 4,
        texels_along_an_element: 1,
        mode: TiledMode::Blocks4KibStandard,
    };
    road.one_texture(&GamesTexture::new(address, small, 70));
    println!("counts: {:?} {:?}", road.said.counts(), road.made.counts());
    println!(
        "command buffers sent: {}; bytes the device says are allocated, before and after: {allocated_before} and {}",
        host.sent(),
        host.allocated_byte_count()
    );
    assert_eq!(road.count("made"), 13);
    assert_eq!(road.count("NOT MADE, THE CAP IS MET: a view written from a level"), 0);
    assert!(host.sent() <= MOST_COMMAND_BUFFERS);
}
