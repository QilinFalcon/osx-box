//! The levels of a streamed texture as the game holds them: what the texture says of itself,
//! in which of the console's layouts its levels lie, where its memory is, and the copy of one
//! level out of that memory into rows.
//!
//! Read in the code of the one build; the comparison with the host's texture in the running
//! game showed the two layouts it met (`docs/textures/texture-loading.md` 7.12), nothing shows the others:
//!
//! - The function that describes a texture to the console reads a byte of flags of sga's
//!   description. With one bit set it says no mode; with another it says one mode, of large
//!   blocks; else the mode is another byte of the description: the console's number of it, or
//!   one value that leaves the choice to the console's library. The number of rows it writes
//!   before it looks at the bits, so "no mode" leaves rows standing.
//! - TAKEN, NOT READ: what the library chooses. The host's source says the small standard
//!   blocks for every texture that is no target; the files of the game, untiled outside it
//!   with that mode, fit, and so did the flat textures compared in the running game. For a
//!   volume nothing shows it. For a texture of one row of texels the same source says rows
//!   (`platform/resource_memory.rs` answers the game's question for its memory by that rule,
//!   and the game holds the answer against its own tables); no such texture was compared.
//! - NOT READ FROM THE TEXTURE: the same function says small display blocks of 256 bytes for
//!   a flat texture whose mode is left to the library when the call that makes it says
//!   programs write it and it is no target. That word of the making is not kept in the
//!   texture. A texture programs write has no bytes of the game's memory, so none comes here.
//! - The texture's memory field names the memory its levels lie in. TAKEN, NOT READ: that the
//!   memory begins where the layout of the whole texture begins, whether it holds every
//!   level or a set of the small ones: the levels a texture holds are the last ones, and the
//!   layouts put the smallest first.
use super::levels_in_rows::{LayoutInRows, RowsDescription};
use super::places::{Fields, PlacesError, read_at};
use super::resource::{ResourcePlaces, read_resource};
use super::texture::{SampleMode, TextureFacts, TextureKind, TexturePlaces, read_texture};
use super::tiled_levels::{NotLaidOut, NotUntiled, TiledDescription, TiledLayout, TiledMode};
use super::tiled_volume::{VolumeDescription, VolumeLayout, VolumeMode};
use crate::pass::bound::ResourceObject;

/// WRITTEN DOWN, NOT DERIVED: the console's number of the mode its library chooses for a
/// texture that is no target (see above), and of the layout in rows. Listed in the README
/// under what is written down.
const MODE_THE_LIBRARY_CHOOSES: u8 = 5;
const MODE_OF_ROWS: u8 = 0;

/// Where a texture says how its levels lie. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamedLevelPlaces {
    description: usize,
    layout_flags_in_description: usize,
    mode_in_description: usize,
    flag_of_no_mode_said: u8,
    flag_of_large_blocks: u8,
    mode_left_to_the_library: u8,
    mode_of_large_blocks: u8,
}

impl StreamedLevelPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        // The function writes a mode with a mark beside it; the number is what is left.
        let mark: u32 = fields.number("texture_layout_mark_of_a_mode")?;
        let large: u32 = fields.number("texture_layout_of_large_blocks")?;
        Ok(Self {
            description: fields.place("texture_description")?,
            layout_flags_in_description: fields.place("texture_description_layout_flags")?,
            mode_in_description: fields.place("texture_description_mode")?,
            flag_of_no_mode_said: fields.number("texture_layout_flag_of_no_mode_said")?,
            flag_of_large_blocks: fields.number("texture_layout_flag_of_large_blocks")?,
            // The code compares a byte; its number is spelled with or without a sign.
            mode_left_to_the_library: fields.bits64("texture_mode_left_to_the_library")? as u8,
            mode_of_large_blocks: u8::try_from(large & !mark).map_err(|_| PlacesError::FieldOutOfRange {
                field: "texture_layout_of_large_blocks",
                value: i64::from(large),
            })?,
        })
    }
}

/// The layout the levels of a texture lie in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LevelsLieIn {
    Rows,
    Blocks(TiledMode),
    /// As `Blocks`, but each level's elements were put row after row ahead of time, inside the
    /// bytes its blocks had (`TiledLayout::byte_offset_in_rows`).
    RowsInPlaceOfBlocks(TiledMode),
    /// A volume's.
    DeepBlocks(VolumeMode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamedLevels {
    pub facts: TextureFacts,
    pub lie_in: LevelsLieIn,
    pub memory_address: usize,
}

/// Why the levels of a texture are not read here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotStreamedLevels {
    /// One row of texels a layer, in a mode of blocks the game names for it: the console has
    /// rows for one row.
    SingleRowInBlocks { consoles_number: u8 },
    /// More than one sample a texel.
    MoreThanOneSample,
    /// The game's description says no mode for it.
    NoModeSaid,
    /// A mode of the console's that is not built: its address needs the GPU's own
    /// configuration (the modes of targets), or the console has it not for this kind.
    ModeNotBuilt { of_a_volume: bool, consoles_number: u8 },
    /// It has no memory now.
    NoMemory,
}

/// What `texture` says of its levels and where they lie. A texture the game placed in
/// memory keeps no address of it: `placed_in` is that memory then, from whoever heard the
/// making.
///
/// # Safety
/// `texture` must be a live texture of sga in the layouts the places describe.
pub unsafe fn read_streamed_levels(
    places: &StreamedLevelPlaces,
    texture_places: &TexturePlaces,
    resource_places: &ResourcePlaces,
    texture: ResourceObject,
    placed_in: Option<usize>,
) -> Result<StreamedLevels, NotStreamedLevels> {
    // SAFETY: the caller's live texture; the flags and the mode are bytes of its description.
    let (facts, memory_address, flags, mode) = unsafe {
        (
            read_texture(texture_places, texture),
            read_resource(resource_places, texture).memory_address,
            read_at::<u8>(texture.0, places.description + places.layout_flags_in_description),
            read_at::<u8>(texture.0, places.description + places.mode_in_description),
        )
    };
    if facts.kind != TextureKind::Volume && facts.sample_mode != SampleMode(0) {
        return Err(NotStreamedLevels::MoreThanOneSample);
    }
    let of_a_volume = facts.kind == TextureKind::Volume;
    // In the order of the game's function: rows where the mode's byte says rows, which the
    // bit for "no mode" leaves and the bit for large blocks writes over.
    if flags & places.flag_of_no_mode_said != 0 && mode != MODE_OF_ROWS {
        return Err(NotStreamedLevels::NoModeSaid);
    }
    let memory_address = match (memory_address, placed_in) {
        (0, None) => return Err(NotStreamedLevels::NoMemory),
        (0, Some(placed_in)) => placed_in,
        (kept, _) => kept,
    };
    let consoles_number = if flags & places.flag_of_no_mode_said != 0 {
        MODE_OF_ROWS
    } else if flags & places.flag_of_large_blocks != 0 {
        places.mode_of_large_blocks
    } else if mode == places.mode_left_to_the_library {
        MODE_THE_LIBRARY_CHOOSES
    } else {
        mode
    };
    let left_to_the_library =
        flags & (places.flag_of_no_mode_said | places.flag_of_large_blocks) == 0 && mode == places.mode_left_to_the_library;
    let lie_in = match (consoles_number, facts.kind) {
        (MODE_OF_ROWS, _) => Some(LevelsLieIn::Rows),
        (_, TextureKind::SingleRow) if left_to_the_library => Some(LevelsLieIn::Rows),
        (consoles_number, TextureKind::SingleRow) => return Err(NotStreamedLevels::SingleRowInBlocks { consoles_number }),
        (number, TextureKind::Volume) => VolumeMode::of_the_consoles_number(number).map(LevelsLieIn::DeepBlocks),
        (number, TextureKind::Flat) => TiledMode::of_the_consoles_number(number).map(LevelsLieIn::Blocks),
    };
    Ok(StreamedLevels {
        facts,
        lie_in: lie_in.ok_or(NotStreamedLevels::ModeNotBuilt {
            of_a_volume,
            consoles_number,
        })?,
        memory_address,
    })
}

/// A texture's extent and element, as every layout needs them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LaidOut {
    /// In texels.
    pub width: u32,
    pub height: u32,
    /// The slices of a volume; 1 for a flat texture.
    pub depth: u32,
    pub level_count: u32,
    pub element_byte_count: u32,
    /// Texels along a side of an element: 1, or 4 for a block format.
    pub texels_along_an_element: u32,
    pub lie_in: LevelsLieIn,
}

/// Where every level of a texture lies in its memory, in whichever layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LevelLayout {
    Rows { layout: LayoutInRows, of_a_volume: bool },
    Blocks(TiledLayout),
    RowsInPlaceOfBlocks(TiledLayout),
    DeepBlocks(VolumeLayout),
}

impl LevelLayout {
    pub fn new(of: LaidOut) -> Result<Self, NotLaidOut> {
        let LaidOut {
            width,
            height,
            depth,
            level_count,
            element_byte_count,
            texels_along_an_element,
            lie_in,
        } = of;
        let tiled = |mode| {
            TiledLayout::new(TiledDescription {
                width,
                height,
                level_count,
                element_byte_count,
                texels_along_an_element,
                mode,
            })
        };
        Ok(match lie_in {
            LevelsLieIn::Rows => Self::Rows {
                layout: LayoutInRows::new(RowsDescription {
                    width,
                    height,
                    depth,
                    level_count,
                    element_byte_count,
                    texels_along_an_element,
                })?,
                of_a_volume: depth > 1,
            },
            LevelsLieIn::Blocks(_) | LevelsLieIn::RowsInPlaceOfBlocks(_) if depth != 1 => return Err(NotLaidOut::Extent),
            LevelsLieIn::Blocks(mode) => Self::Blocks(tiled(mode)?),
            LevelsLieIn::RowsInPlaceOfBlocks(mode) => Self::RowsInPlaceOfBlocks(tiled(mode)?),
            LevelsLieIn::DeepBlocks(mode) => Self::DeepBlocks(VolumeLayout::new(VolumeDescription {
                width,
                height,
                depth,
                level_count,
                element_byte_count,
                texels_along_an_element,
                mode,
            })?),
        })
    }

    /// The slices `level` has: of a volume its depth there, else 1.
    fn slice_count(&self, level: u32) -> Option<u32> {
        Some(match self {
            Self::Rows { layout, .. } => layout.level(level)?.depth,
            Self::Blocks(layout) | Self::RowsInPlaceOfBlocks(layout) => layout.level(level).map(|_| 1)?,
            Self::DeepBlocks(layout) => layout.level(level)?.depth,
        })
    }

    /// The bytes memory has to have from its beginning to hold `level` of `layer` (of a
    /// volume: every slice of the level). The layers before it lie before it whole; a volume
    /// in deep blocks is held whole or not at all.
    pub fn byte_count_to_read(&self, level: u32, layer: u32) -> Option<u64> {
        match self {
            Self::Rows { layout, of_a_volume } => {
                let last_chain = if *of_a_volume { layout.level(level)?.depth - 1 } else { layer };
                Some(u64::from(last_chain) * layout.chain_byte_count() + layout.byte_count_from(level)?)
            }
            Self::Blocks(layout) | Self::RowsInPlaceOfBlocks(layout) => layout.byte_count_from_in_a_layer(level, layer),
            Self::DeepBlocks(layout) => layout.level(level).map(|_| layout.byte_count()),
        }
    }

    /// Copies `level` of `layer` out of `memory`, which begins where the texture's memory
    /// begins, into `rows`: the level's elements row after row, of a volume slice after slice.
    pub fn untile(&self, level: u32, layer: u32, memory: &[u8], rows: &mut [u8]) -> Result<(), NotUntiled> {
        match self {
            Self::Rows {
                layout,
                of_a_volume: false,
            } => layout.copy_level_of_a_chain(level, layer, memory, rows),
            Self::Rows { layout, of_a_volume: true } => {
                let slice_count = self.slice_count(level).ok_or(NotUntiled::NoSuchLevel)? as usize;
                if rows.len() % slice_count != 0 {
                    return Err(NotUntiled::RowsOfAnotherSize);
                }
                let slice_byte_count = (rows.len() / slice_count).max(1);
                (rows.chunks_exact_mut(slice_byte_count).enumerate())
                    .try_for_each(|(slice, rows)| layout.copy_level_of_a_chain(level, slice as u32, memory, rows))
            }
            Self::Blocks(layout) => layout.untile_level_of_a_layer(level, layer, memory, rows),
            Self::RowsInPlaceOfBlocks(layout) => layout.copy_level_in_rows(level, layer, memory, rows),
            Self::DeepBlocks(layout) => layout.untile_level(level, memory, rows),
        }
    }
}

/// Copies `level` of `layer` out of the game's memory at `memory_address` into `rows`
/// (`LevelLayout::untile`).
///
/// # Safety
/// From `memory_address` on, the bytes `layout.byte_count_to_read(level, layer)` counts must
/// be readable and must not be freed while this runs.
pub unsafe fn untile_a_level_of_the_game(
    layout: &LevelLayout,
    memory_address: usize,
    level: u32,
    layer: u32,
    rows: &mut [u8],
) -> Result<(), NotUntiled> {
    let byte_count = layout.byte_count_to_read(level, layer).ok_or(NotUntiled::NoSuchLevel)?;
    // SAFETY: the caller's readable bytes, no more than the level needs.
    let memory = unsafe { std::slice::from_raw_parts(memory_address as *const u8, byte_count as usize) };
    layout.untile(level, layer, memory, rows)
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of};
    use super::super::resource::tests::resource_places;
    use super::*;

    const DESCRIPTION: usize = 0x38;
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
    ];
    const MEMORY: usize = 8;

    /// A texture of 256 by 256 with nine levels and `layer_count` layers or slices, with
    /// `flags`, the mode left to the library, and `memory`.
    fn texture(flags: u8, layer_count: u16, memory: usize) -> Object {
        Object::new(0x50)
            .put(DESCRIPTION, 256u16)
            .put(DESCRIPTION + 2, 256u16)
            .put(DESCRIPTION + 4, layer_count)
            .put(DESCRIPTION + 6, 1u8)
            .put(DESCRIPTION + 7, 98u8)
            .put(DESCRIPTION + 8, 0xffu8)
            .put(DESCRIPTION + 10, 9u8)
            .put(DESCRIPTION + 12, flags)
            .put(MEMORY, memory)
    }

    fn read(texture: &Object) -> Result<StreamedLevels, NotStreamedLevels> {
        let places = StreamedLevelPlaces::from_fields(value_of(FIELDS)).unwrap();
        let texture_places = TexturePlaces::from_fields(value_of(FIELDS)).unwrap();
        // SAFETY: the texture lives here and is as long as the places need.
        unsafe {
            read_streamed_levels(
                &places,
                &texture_places,
                &resource_places(),
                ResourceObject(texture.address()),
                None,
            )
        }
    }

    #[test]
    fn the_flags_and_the_mode_of_the_description_say_the_layout() {
        let left_to_the_library = read(&texture(0x3, 1, 0x7000)).unwrap();
        assert_eq!(
            (left_to_the_library.lie_in, left_to_the_library.memory_address),
            (LevelsLieIn::Blocks(TiledMode::Blocks4KibStandard), 0x7000)
        );
        assert_eq!((left_to_the_library.facts.width, left_to_the_library.facts.mip_count), (256, 9));
        // The flag of large blocks goes before the mode.
        let large = read(&texture(0x13, 1, 0x7000).put(DESCRIPTION + 8, 6u8)).unwrap();
        assert_eq!(large.lie_in, LevelsLieIn::Blocks(TiledMode::Blocks64KibDisplay));
        assert_eq!(read(&texture(0x18, 1, 0x7000)), Err(NotStreamedLevels::NoModeSaid));
        let rows_left = read(&texture(0x18, 1, 0x7000).put(DESCRIPTION + 8, 0u8)).unwrap();
        assert_eq!(rows_left.lie_in, LevelsLieIn::Rows);
        let named = |mode: u8| read(&texture(0, 1, 0x7000).put(DESCRIPTION + 8, mode)).map(|levels| levels.lie_in);
        assert_eq!(named(0), Ok(LevelsLieIn::Rows));
        assert_eq!(named(9), Ok(LevelsLieIn::Blocks(TiledMode::Blocks64KibStandard)));
        assert_eq!(
            named(27),
            Err(NotStreamedLevels::ModeNotBuilt {
                of_a_volume: false,
                consoles_number: 27
            })
        );
    }

    #[test]
    fn a_volume_lies_in_deep_blocks_or_in_rows_and_in_no_mode_of_a_flat_texture() {
        let volume = |flags: u8, mode: u8| {
            read(&texture(flags, 64, 0x7000).put(DESCRIPTION + 6, 5u8).put(DESCRIPTION + 8, mode))
                .map(|levels| (levels.lie_in, levels.facts.depth))
        };
        assert_eq!(volume(0, 0xff), Ok((LevelsLieIn::DeepBlocks(VolumeMode::Blocks4Kib), 64)));
        assert_eq!(volume(0, 9), Ok((LevelsLieIn::DeepBlocks(VolumeMode::Blocks64Kib), 64)));
        assert_eq!(volume(0, 0), Ok((LevelsLieIn::Rows, 64)));
        // The console has no large display blocks for a volume.
        assert_eq!(
            volume(0x10, 0xff),
            Err(NotStreamedLevels::ModeNotBuilt {
                of_a_volume: true,
                consoles_number: 10
            })
        );
    }

    #[test]
    fn one_row_of_texels_lies_in_rows_where_the_mode_is_left_to_the_library_or_says_rows() {
        let one_row = |flags: u8, mode: u8| read(&texture(flags, 3, 0x7000).put(DESCRIPTION + 6, 0u8).put(DESCRIPTION + 8, mode));
        let left_to_the_library = one_row(0, 0xff).unwrap();
        assert_eq!(left_to_the_library.lie_in, LevelsLieIn::Rows);
        // The game does not read the height of one row; three layers of it.
        let facts = left_to_the_library.facts;
        assert_eq!(
            (facts.kind, facts.width, facts.height, facts.layer_count),
            (TextureKind::SingleRow, 256, 1, 3)
        );
        assert_eq!(one_row(0, 0).map(|levels| levels.lie_in), Ok(LevelsLieIn::Rows));
        assert_eq!(one_row(0, 9), Err(NotStreamedLevels::SingleRowInBlocks { consoles_number: 9 }));
        assert_eq!(
            one_row(0x10, 0xff),
            Err(NotStreamedLevels::SingleRowInBlocks { consoles_number: 10 })
        );
    }

    #[test]
    fn a_texture_of_layers_is_read_and_one_without_memory_is_not() {
        assert_eq!(read(&texture(0, 6, 0x7000)).unwrap().facts.layer_count, 6);
        assert_eq!(read(&texture(0, 1, 0)), Err(NotStreamedLevels::NoMemory));
    }

    fn laid_out(lie_in: LevelsLieIn, depth: u32) -> LaidOut {
        LaidOut {
            width: 64,
            height: 64,
            depth,
            level_count: 7,
            element_byte_count: 8,
            texels_along_an_element: 4,
            lie_in,
        }
    }

    #[test]
    fn every_layout_untiles_what_its_own_layout_untiles() {
        // A volume in rows: slice after slice, each from its own chain.
        let layout = LevelLayout::new(laid_out(LevelsLieIn::Rows, 4)).unwrap();
        let LevelLayout::Rows { layout: in_rows, .. } = &layout else {
            panic!("rows");
        };
        let needed = layout.byte_count_to_read(1, 0).unwrap();
        assert_eq!(needed, in_rows.chain_byte_count() + in_rows.byte_count_from(1).unwrap());
        let memory: Vec<u8> = (0..needed).map(|place| (place * 5 + place / 199) as u8).collect();
        let mut rows = vec![0u8; 8 * 8 * 8 * 2];
        layout.untile(1, 0, &memory, &mut rows).unwrap();
        let mut second_slice = vec![0u8; 8 * 8 * 8];
        in_rows.copy_level_of_a_chain(1, 1, &memory, &mut second_slice).unwrap();
        assert_eq!(rows[8 * 8 * 8..], second_slice[..]);
        assert_eq!(
            layout.untile(1, 0, &memory[..memory.len() - 1], &mut rows),
            Err(NotUntiled::MemoryTooShort)
        );
        // A flat texture cannot lie in a volume's blocks and the other way about.
        assert_eq!(
            LevelLayout::new(laid_out(LevelsLieIn::Blocks(TiledMode::Blocks4KibStandard), 4)),
            Err(NotLaidOut::Extent)
        );
        // A volume in deep blocks is read whole.
        let deep = LevelLayout::new(laid_out(LevelsLieIn::DeepBlocks(VolumeMode::Blocks4Kib), 4)).unwrap();
        assert_eq!(deep.byte_count_to_read(6, 0), deep.byte_count_to_read(0, 0));
        assert_eq!(deep.byte_count_to_read(7, 0), None);
    }

    #[test]
    fn a_level_is_untiled_from_memory_that_ends_with_it() {
        let layout = LevelLayout::new(laid_out(LevelsLieIn::Blocks(TiledMode::Blocks4KibStandard), 1)).unwrap();
        let memory: Vec<u8> = (0..layout.byte_count_to_read(3, 0).unwrap()).map(|place| place as u8).collect();
        let mut from_the_game = vec![0u8; 2 * 2 * 8];
        let mut from_the_slice = from_the_game.clone();
        // SAFETY: the vector is as long as the level and the smaller ones take.
        unsafe { untile_a_level_of_the_game(&layout, memory.as_ptr() as usize, 3, 0, &mut from_the_game) }.unwrap();
        layout.untile(3, 0, &memory, &mut from_the_slice).unwrap();
        assert_eq!(from_the_game, from_the_slice);
        assert_ne!(from_the_game, vec![0u8; 2 * 2 * 8]);
    }
}
