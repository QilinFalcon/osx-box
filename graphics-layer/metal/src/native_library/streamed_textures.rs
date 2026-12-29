//! The library as the maker of the streamed textures (`native/library_streamed_textures.h`,
//! entries 48 to 55, 60 and 61): every answer is the library's, at the layer's page size.
//!
//! A texture, a heap and a staging are held once by this maker from their making and go back
//! through the library's `give_back`, which keeps each until the next commit has run. A view
//! is let go at once: whoever asks holds it back until no list that names it can run.
use super::{Entry, NativeLibrary};
use crate::list::BufferHandle;
use crate::render_pass::TextureHandle;
use crate::streamed_texture::{STREAMED_TEXTURE_PAGE_SIZE, STREAMED_TEXTURE_WORD_COUNT, StreamedTextureDescription};
use crate::textures_over_pages::{PagesOfABox, PagesOfATexture};
use crate::streamed_textures_of_the_layer::{DeviceMemory, HeapHandle, MadeTexture, MadeView, Staging, StreamedTextureMaker, TilesOfALevel};
use std::ptr::NonNull;

/// As `GRAPHICS_LAYER_LIBRARY_STREAMED_MOST_LEVELS`.
const MOST_LEVELS: usize = 17;
const PAGE_KIBIBYTE_COUNT: u64 = STREAMED_TEXTURE_PAGE_SIZE.kibibyte_count() as u64;

#[repr(C)]
struct TileMeasuresWords {
    page_kibibyte_count: u64,
    gives_pages_of_a_heap: u64,
    tile_byte_count: u64,
}

#[repr(C)]
struct StreamedTextureWords {
    description: [u64; STREAMED_TEXTURE_WORD_COUNT],
    page_kibibyte_count: u64,
    texture: u64,
    first_level_in_the_tail: u64,
    tile_counts: [u64; MOST_LEVELS],
}

#[repr(C)]
struct PagesOfABoxWords {
    level: u32,
    tiles: [u32; 4],
    first_page: u32,
    section: u64,
}

#[repr(C)]
struct PagesOfATextureWords {
    texture: u64,
    boxes: *const PagesOfABoxWords,
    count: u64,
    are_mapped: u64,
}

#[repr(C)]
struct MapPagesWords {
    textures: *mut PagesOfATextureWords,
    count: u64,
}

#[repr(C)]
struct TileHeapWords {
    tile_count: u64,
    page_kibibyte_count: u64,
    heap: u64,
}

#[repr(C)]
struct TilesChangeWords {
    texture: u64,
    heap: u64,
    page_kibibyte_count: u64,
    gives: *const [u32; 2],
    give_count: u64,
    taken_levels: *const u32,
    taken_count: u64,
    changed_count: u64,
}

#[repr(C)]
struct StreamedViewWords {
    texture: u64,
    first_level: u64,
    view: u64,
    resource_id: u64,
}

#[repr(C)]
struct StagingWords {
    byte_count: u64,
    buffer: u64,
    bytes: u64,
}

#[repr(C)]
struct DeviceMemoryWords {
    allocated: u64,
    recommended_working_set: u64,
}

impl NativeLibrary {
    fn made_streamed_texture(&self, entry: Entry, description: StreamedTextureDescription) -> Option<MadeTexture> {
        let mut words = StreamedTextureWords {
            description: description.words(),
            page_kibibyte_count: PAGE_KIBIBYTE_COUNT,
            texture: 0,
            first_level_in_the_tail: 0,
            tile_counts: [0; MOST_LEVELS],
        };
        self.enter(entry, &mut words);
        (words.texture != 0).then(|| MadeTexture {
            handle: TextureHandle(words.texture),
            first_level_in_the_tail: words.first_level_in_the_tail as u32,
            tile_counts: words
                .tile_counts
                .iter()
                .take(description.mip_count as usize)
                .map(|count| *count as u32)
                .collect(),
        })
    }
}

impl StreamedTextureMaker for NativeLibrary {
    fn tile_measures(&self) -> Option<(bool, u64)> {
        let mut words = TileMeasuresWords {
            page_kibibyte_count: PAGE_KIBIBYTE_COUNT,
            gives_pages_of_a_heap: 0,
            tile_byte_count: 0,
        };
        self.enter(Entry::TileMeasures, &mut words);
        Some((words.gives_pages_of_a_heap != 0, words.tile_byte_count))
    }

    fn memory_of_the_device(&self) -> Option<DeviceMemory> {
        let mut words = DeviceMemoryWords {
            allocated: 0,
            recommended_working_set: 0,
        };
        self.enter(Entry::DeviceMemory, &mut words);
        Some(DeviceMemory {
            allocated: words.allocated,
            recommended_working_set: words.recommended_working_set,
        })
    }

    fn texture(&self, description: StreamedTextureDescription) -> Option<MadeTexture> {
        self.made_streamed_texture(Entry::StreamedTexture, description)
    }

    fn texture_over_pages(&self, description: StreamedTextureDescription) -> Option<MadeTexture> {
        self.made_streamed_texture(Entry::TextureOverPages, description)
    }

    fn map_pages(&self, textures: &[PagesOfATexture]) -> Vec<bool> {
        let words = |of: &PagesOfABox| PagesOfABoxWords { level: of.level, tiles: of.tiles, first_page: of.first_page, section: of.section.0 };
        let boxes: Vec<Vec<_>> = textures.iter().map(|of| of.boxes.iter().map(words).collect()).collect();
        let of_a_texture = |(of, boxes): (&PagesOfATexture, &Vec<PagesOfABoxWords>)| PagesOfATextureWords {
            texture: of.texture.0,
            boxes: boxes.as_ptr(),
            count: boxes.len() as u64,
            are_mapped: 0,
        };
        let mut words: Vec<_> = textures.iter().zip(&boxes).map(of_a_texture).collect();
        self.enter(Entry::MapPages, &mut MapPagesWords { textures: words.as_mut_ptr(), count: words.len() as u64 });
        words.iter().map(|of| of.are_mapped != 0).collect()
    }

    fn let_a_texture_go(&self, texture: TextureHandle) {
        // SAFETY: made by `texture` above and held by this maker alone; the caller lets it go
        // once (the trait's order), and names it in no later list.
        unsafe { self.give_back(texture.0) }
    }

    fn let_a_view_go(&self, view: TextureHandle) {
        self.enter(Entry::LetAViewGo, &mut { view.0 });
    }

    fn view_from(&self, texture: TextureHandle, first_level: u32) -> Option<MadeView> {
        let mut words = StreamedViewWords {
            texture: texture.0,
            first_level: first_level.into(),
            view: 0,
            resource_id: 0,
        };
        self.enter(Entry::StreamedView, &mut words);
        (words.view != 0).then_some(MadeView {
            handle: TextureHandle(words.view),
            resource_id: words.resource_id,
        })
    }

    fn heap(&self, tile_count: u32) -> Option<HeapHandle> {
        let mut words = TileHeapWords {
            tile_count: tile_count.into(),
            page_kibibyte_count: PAGE_KIBIBYTE_COUNT,
            heap: 0,
        };
        self.enter(Entry::TileHeap, &mut words);
        (words.heap != 0).then_some(HeapHandle(words.heap))
    }

    fn let_a_heap_go(&self, heap: HeapHandle) {
        // SAFETY: as `let_a_texture_go`.
        unsafe { self.give_back(heap.0) }
    }

    fn change_the_tiles(&self, texture: TextureHandle, heap: Option<HeapHandle>, gives: &[TilesOfALevel], taken_levels: &[u32]) {
        let gives: Vec<[u32; 2]> = gives.iter().map(|give| [give.level, give.first_tile]).collect();
        let mut words = TilesChangeWords {
            texture: texture.0,
            heap: heap.map_or(0, |heap| heap.0),
            page_kibibyte_count: PAGE_KIBIBYTE_COUNT,
            gives: gives.as_ptr(),
            give_count: gives.len() as u64,
            taken_levels: taken_levels.as_ptr(),
            taken_count: taken_levels.len() as u64,
            changed_count: 0,
        };
        self.enter(Entry::ChangeTiles, &mut words);
    }

    fn staging(&self, byte_count: usize) -> Option<Staging> {
        let mut words = StagingWords {
            byte_count: byte_count as u64,
            buffer: 0,
            bytes: 0,
        };
        self.enter(Entry::Staging, &mut words);
        Some(Staging {
            buffer: BufferHandle(words.buffer),
            bytes: NonNull::new(words.bytes as *mut u8).filter(|_| words.buffer != 0)?,
        })
    }

    fn let_a_staging_go(&self, staging: BufferHandle) {
        // SAFETY: as `let_a_texture_go`.
        unsafe { self.give_back(staging.0) }
    }
}
