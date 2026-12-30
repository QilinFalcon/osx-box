//! A streamed texture of the game's as the layer makes and reads it: the description the
//! device is asked with, how its levels lie in the game's memory, and their rows untiled out
//! of that memory.
use super::*;
use crate::memory::how_bytes_lie::PutAheadOfTime;
use crate::resources::streamed_levels::LevelsLieIn;
use std::cmp::Reverse;
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};

static BYTES_COPIED_AS_ROWS: AtomicU64 = AtomicU64::new(0);
pub(super) static BYTES_COPIED_BY_THE_GPU: AtomicU64 = AtomicU64::new(0);
static BYTES_UNTILED: AtomicU64 = AtomicU64::new(0);
/// How often a level of such a texture was untiled, and the bytes.
static UNTILED: LazyLock<Mutex<HashMap<(StreamedTextureDescription, LevelsLieIn), [u64; 2]>>> = LazyLock::new(Mutex::default);
const DEAREST_REPORTED: usize = 24;

pub(super) fn counts() -> Vec<(&'static str, u64)> {
    let mut dearest: Vec<_> = UNTILED.lock().unwrap_or_else(PoisonError::into_inner).iter().map(|(which, counted)| (*which, *counted)).collect();
    dearest.sort_unstable_by_key(|(_, [_, bytes])| Reverse(*bytes));
    let mut counts = vec![
        ("bytes in rows the GPU copied out of the game's own pages", BYTES_COPIED_BY_THE_GPU.load(Ordering::Relaxed)),
        ("bytes in rows the processor copied", BYTES_COPIED_AS_ROWS.load(Ordering::Relaxed)),
        ("bytes that were untiled", BYTES_UNTILED.load(Ordering::Relaxed)),
    ];
    counts.extend(dearest.into_iter().take(DEAREST_REPORTED).flat_map(|((of, lie_in), [times, bytes])| {
        let StreamedTextureDescription { pixel_format_metal_number: format, width, height, mip_count, layer_count, depth } = of;
        let which = format!("{width}x{height}x{depth} levels {mip_count} layers {layer_count} format {format} {lie_in:?}");
        [(kept_name(format!("untiled bytes: {which}")), bytes), (kept_name(format!("untiled times: {which}")), times)]
    }));
    counts
}

/// A streamed texture of the game's as the layer makes and reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Described {
    pub(super) description: StreamedTextureDescription,
    pub(super) laid_out: LaidOut,
    pub(super) memory_address: usize,
    /// Its bytes were put as Metal keeps them (`in_place`), not as `laid_out` says.
    pub(super) is_in_tiles: bool,
    /// For a texture of layers, the row that counts it by its layers and sga's number for its
    /// kind: sga has more than one number for a flat texture, and which is a cube was not read.
    pub(super) row_of_layers: Option<&'static str>,
}

impl Described {
    /// `placed_in`: the memory the game placed the texture in, for one that keeps no address.
    ///
    /// # Safety
    /// `texture` must be a live texture of sga in the layouts the places describe.
    pub(super) unsafe fn of(places: &Places, texture: ResourceObject, placed_in: Option<usize>) -> Result<Self, &'static str> {
        // SAFETY: passed on from the caller.
        let levels =
            unsafe { read_streamed_levels(&places.levels, &places.textures, &places.resources, texture, placed_in) }.map_err(|not| {
                match not {
                    NotStreamedLevels::SingleRowInBlocks { consoles_number } => kept_name(format!(
                        "NOT OURS: one row of texels in the console's mode {consoles_number}, which has rows for one row"
                    )),
                    NotStreamedLevels::MoreThanOneSample => "NOT OURS: more than one sample a texel",
                    NotStreamedLevels::NoModeSaid => "NOT OURS: the game says no tiled mode for it",
                    NotStreamedLevels::ModeNotBuilt {
                        of_a_volume,
                        consoles_number,
                    } => kept_name(format!(
                        "NOT OURS: {} in the console's mode {consoles_number}, which is not built",
                        if of_a_volume { "a volume" } else { "a flat texture" }
                    )),
                    NotStreamedLevels::NoMemory => "NOT OURS: no memory at a view written from a level",
                }
            })?;
        let facts = levels.facts;
        // Only what the console tiles is put otherwise ahead of time. What the book says of the memory
        // of any other texture it says of the one that lay there before.
        let is_put_ahead = matches!(levels.lie_in, LevelsLieIn::Blocks(_));
        let put = is_put_ahead.then(|| super::super::memory_of_the_game::how_bytes_lie_at(levels.memory_address as u64)).flatten();
        let format = format_of_a_streamed_texture(facts.format).ok_or_else(|| {
            let number = facts.format.0;
            kept_name(format!("NOT OURS: a format without a line in the table: sga's {number}"))
        })?;
        Ok(Self {
            description: StreamedTextureDescription {
                pixel_format_metal_number: format.pixel_format_metal_number,
                width: facts.width,
                height: facts.height,
                mip_count: facts.mip_count,
                layer_count: facts.layer_count,
                depth: facts.depth,
            },
            laid_out: LaidOut {
                width: facts.width,
                height: facts.height,
                depth: facts.depth,
                level_count: facts.mip_count,
                element_byte_count: format.element_byte_count,
                texels_along_an_element: format.texels_along_an_element,
                lie_in: match levels.lie_in {
                    LevelsLieIn::Blocks(mode) if put == Some(PutAheadOfTime::InRows) => LevelsLieIn::RowsInPlaceOfBlocks(mode),
                    lie_in => lie_in,
                },
            },
            memory_address: levels.memory_address,
            is_in_tiles: put == Some(PutAheadOfTime::InTiles),
            row_of_layers: (facts.layer_count > 1).then(|| {
                let (layer_count, kind_number) = (facts.layer_count, facts.kind_number);
                kept_name(format!(
                    "described: flat with {layer_count} layers, sga's kind number {kind_number}"
                ))
            }),
        })
    }

    pub(super) fn layout(&self) -> Result<LevelLayout, &'static str> {
        LevelLayout::new(self.laid_out).map_err(|_| "NOT BROUGHT: A TEXTURE NO LAYOUT LAYS OUT")
    }

    /// The rows of `level` of `layer`: its elements, row after row, of a volume slice after
    /// slice.
    pub(super) fn rows_of(&self, level: u32, layer: u32) -> RowsOfALevel {
        let of = &self.laid_out;
        let size = [(of.width >> level).max(1), (of.height >> level).max(1)];
        RowsOfALevel {
            level,
            layer,
            size,
            row_byte_count: size[0].div_ceil(of.texels_along_an_element) * of.element_byte_count,
            row_count: size[1].div_ceil(of.texels_along_an_element),
            slice_count: (of.depth >> level).max(1),
        }
    }

    /// The rows of `levels`, level after level, each with all its layers.
    pub(super) fn rows_of_levels(&self, levels: Range<u32>) -> Vec<RowsOfALevel> {
        levels
            .flat_map(|level| (0..self.description.layer_count).map(move |layer| (level, layer)))
            .map(|(level, layer)| self.rows_of(level, layer))
            .collect()
    }

    /// The bytes of the game's memory `levels` are read out of: from the texture's first byte
    /// on, the smallest levels lying first. None where no layout lays the texture out.
    pub(super) fn bytes_read_for(&self, levels: &Range<u32>) -> Range<usize> {
        let last_layer = self.description.layer_count - 1;
        let byte_count = self
            .layout()
            .ok()
            .and_then(|layout| layout.byte_count_to_read(levels.start, last_layer))
            .unwrap_or(0);
        self.memory_address..self.memory_address + byte_count as usize
    }

    /// What the book counts the texture as: the rows of all its levels and layers.
    pub(super) fn whole(&self) -> WholeTexture {
        WholeTexture {
            level_count: self.laid_out.level_count,
            byte_count: self
                .rows_of_levels(0..self.laid_out.level_count)
                .iter()
                .map(|rows| rows.byte_count() as u64)
                .sum(),
        }
    }

    /// Whether one level of one layer lies inside the bytes the game counts for the texture's
    /// memory. What lies behind them may have no page at all: a streamed texture has pages for
    /// the levels it shows alone.
    ///
    /// # Safety
    /// `texture` must be the live texture this was described from.
    unsafe fn is_there(&self, places: &Places, texture: ResourceObject, layout: &LevelLayout, rows: &RowsOfALevel) -> Result<(), &'static str> {
        // SAFETY: the caller's live texture.
        let there = unsafe { byte_count_of_the_memory(&places.views, texture) };
        // A texture that is whole from its making counts no bytes; a streamed one always
        // does (the game writes "nothing" for one that counts none).
        if there != 0 && layout.byte_count_to_read(rows.level, rows.layer) > Some(there) {
            return Err(match (self.description.depth, self.description.layer_count) {
                (1, 1) => "NOT BROUGHT: A LEVEL THAT LIES PAST THE BYTES THE GAME COUNTS FOR THE TEXTURE",
                (1, _) => "NOT BROUGHT: A LAYER THAT LIES PAST THE BYTES THE GAME COUNTS FOR THE TEXTURE",
                _ => "NOT BROUGHT: A VOLUME THAT LIES PAST THE BYTES THE GAME COUNTS FOR THE TEXTURE",
            });
        }
        Ok(())
    }

    /// Where `levels` lie in the buffers of the game's pages, for a list to copy them out of:
    /// of a texture whose levels were put into rows ahead of time. Nothing for any other, and
    /// where a byte stands in no buffer: those are read by the processor.
    ///
    /// # Safety
    /// As for `is_there`.
    pub(super) unsafe fn in_the_games_pages(
        &self,
        places: &Places,
        texture: ResourceObject,
        layout: &LevelLayout,
        levels: &[RowsOfALevel],
        parts_to_copy: fn(BytesOfTheGame) -> Option<Vec<Piece>>,
    ) -> Option<Vec<BoxOfALevel>> {
        let LevelLayout::RowsInPlaceOfBlocks(tiled) = layout else { return None };
        let mut boxes = Vec::with_capacity(levels.len());
        for rows in levels {
            // SAFETY: passed on from the caller.
            unsafe { self.is_there(places, texture, layout, rows) }.ok()?;
            let bytes = BytesOfTheGame {
                address: self.memory_address as u64 + tiled.byte_offset_in_rows_of_a_layer(rows.level, rows.layer)?,
                byte_count: rows.byte_count() as u64,
            };
            let parts = parts_to_copy(bytes)?;
            boxes.extend(boxes_of_a_level(rows, self.laid_out.texels_along_an_element, bytes.address, &parts)?);
        }
        Some(boxes)
    }

    /// Untiles the rows of one level of one layer out of the game's memory: only what is there
    /// (`is_there`).
    ///
    /// # Safety
    /// `texture` must be the live texture this was described from, with its memory as then.
    pub(super) unsafe fn untile(
        &self,
        places: &Places,
        texture: ResourceObject,
        layout: &LevelLayout,
        rows: &RowsOfALevel,
        into: &mut [u8],
    ) -> Result<(), &'static str> {
        // SAFETY: passed on from the caller.
        unsafe { self.is_there(places, texture, layout, rows) }?;
        let counted = match layout {
            LevelLayout::RowsInPlaceOfBlocks(_) => &BYTES_COPIED_AS_ROWS,
            _ => {
                let mut untiled = UNTILED.lock().unwrap_or_else(PoisonError::into_inner);
                let [times, bytes] = untiled.entry((self.description, self.laid_out.lie_in)).or_default();
                (*times, *bytes) = (*times + 1, *bytes + into.len() as u64);
                &BYTES_UNTILED
            }
        };
        counted.fetch_add(into.len() as u64, Ordering::Relaxed);
        // SAFETY: the caller's texture holds the level and the smaller ones of the layer, and
        // the layers before it, in its memory.
        unsafe { untile_a_level_of_the_game(layout, self.memory_address, rows.level, rows.layer, into) }
            .map_err(|_| "NOT BROUGHT: A LEVEL THE LAYOUT DID NOT UNTILE")
    }
}
