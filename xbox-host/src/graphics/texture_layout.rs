//! Where the texels of a texture lie, as the console's library tells the game before there is
//! a texture. The rules are `seams`'s; here they are put as the game asks for them.
use graphics_layer::platform::resource_description::{Dimension, FLAG_COLOUR_TARGET, FLAG_DEPTH_TARGET, ResourceDescription};
use graphics_layer::platform::resource_memory::{Element, element_of};
use graphics_layer::resources::levels_in_rows::{LayoutInRows, RowsDescription};
use graphics_layer::resources::tiled_levels::{NotLaidOut, TiledDescription, TiledLayout, TiledMode};
use graphics_layer::resources::tiled_volume::{VolumeDescription, VolumeLayout, VolumeMode};
use thiserror::Error;

/// A layout number from here on names a mode of blocks in its lowest byte.
const NAMES_A_MODE: u32 = 0x100;
const ROWS: u32 = 1;
/// The mode without blocks is rows too.
const ROWS_AS_A_MODE: u32 = NAMES_A_MODE;
const BLOCKS_OF_4_KIB: u32 = NAMES_A_MODE | 5;
const BLOCKS_OF_DEPTH: u32 = NAMES_A_MODE | 24;
const BLOCKS_OF_TARGETS: u32 = NAMES_A_MODE | 27;

const TILE: u64 = 64 << 10;

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum NoLayout {
    #[error("a buffer has no texels")]
    Buffer,
    #[error("no element of format {0} is known")]
    Format(u32),
    #[error("layout {0:#x} is not known")]
    Layout(u32),
    #[error("the extent is no texture's")]
    Extent,
    #[error("texels of several samples are not laid out here")]
    Samples,
}

impl From<NotLaidOut> for NoLayout {
    fn from(_: NotLaidOut) -> Self {
        Self::Extent
    }
}

/// The layout the console takes where the game names none: the same `seams` takes for a
/// texture that leaves it open.
pub fn layout_of_the_consoles_choice(description: &ResourceDescription) -> u32 {
    match description.flags() {
        _ if description.dimension() == Some(Dimension::Line) => ROWS_AS_A_MODE,
        flags if flags & FLAG_DEPTH_TARGET != 0 => BLOCKS_OF_DEPTH,
        flags if flags & FLAG_COLOUR_TARGET != 0 => BLOCKS_OF_TARGETS,
        _ => BLOCKS_OF_4_KIB,
    }
}

/// The mode whose blocks hold as much, and whether its texels lie at the same places too: they
/// do not for the modes from 16 on, which need the GPU's own configuration.
fn plain_mode(number: u32) -> Option<(TiledMode, bool)> {
    let plain = match number {
        21..=23 => 5,
        17 | 18 | 24..=27 => 9,
        plain => plain,
    };
    Some((TiledMode::of_the_consoles_number(plain as u8)?, plain == number))
}

enum Places {
    Rows(LayoutInRows),
    Blocks {
        layout: TiledLayout,
        are_exact: bool,
    },
    /// Of a volume, whose blocks are some slices deep.
    DeepBlocks(VolumeLayout),
}

/// One plane of a texture: its texels, or the stencil behind them.
pub struct TextureLayout {
    places: Places,
    /// From the texture's first byte.
    begins: u64,
    level_count: u32,
    layer_count: u32,
    /// 1 for what is no volume.
    depth: u32,
    element_byte_count: u32,
    /// Of level 0, in elements.
    width: u32,
    height: u32,
}

/// One level of one layer, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    pub byte_offset: u64,
    pub byte_count: u64,
    pub row_byte_count: u32,
}

/// The console's GPU maps a texture's memory in tiles of 64 KiB. The small levels share the
/// first; each larger level has tiles of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TilesOfALevel {
    pub across: u32,
    pub down: u32,
    pub first: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tiles {
    pub count: u32,
    /// The texels of a tile.
    pub width: u32,
    pub height: u32,
    /// The levels that have tiles of their own, and those that share.
    pub own_count: u32,
    pub shared_count: u32,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum NotCopied {
    #[error("where the texels lie is the GPU's own matter")]
    PlacesNotKnown,
    #[error("there is no such level")]
    NoSuchLevel,
    #[error("there is no such plane")]
    NoSuchPlane,
}

impl TextureLayout {
    /// The planes of a texture: one, or two where the format has stencil.
    pub fn of_each_plane(description: &ResourceDescription) -> Result<Vec<Self>, NoLayout> {
        let element = element_of(description.format()).ok_or(NoLayout::Format(description.format()))?;
        let mut planes = vec![Self::new(description, element, 0)?];
        if element.has_stencil {
            let of_stencil = Element { byte_count: 1, texels_along: 1, has_stencil: false };
            let mut stencil = Self::new(description, of_stencil, 0)?;
            stencil.begins = planes[0].byte_count().next_multiple_of(stencil.alignment());
            planes.push(stencil);
        }
        Ok(planes)
    }

    fn new(description: &ResourceDescription, element: Element, begins: u64) -> Result<Self, NoLayout> {
        let is_volume = match description.dimension() {
            None | Some(Dimension::Buffer) => return Err(NoLayout::Buffer),
            Some(dimension) => dimension == Dimension::Volume,
        };
        if description.sample_count() != 1 {
            return Err(NoLayout::Samples);
        }
        let width = u32::try_from(description.width()).map_err(|_| NoLayout::Extent)?;
        let (height, level_count) = (description.height(), description.level_count());
        let (element_byte_count, texels_along_an_element) = (element.byte_count, element.texels_along);
        let slices_or_layers = description.depth_or_layer_count().max(1);
        let (depth, layer_count) = if is_volume { (slices_or_layers, 1) } else { (1, slices_or_layers) };
        let places = match description.layout() {
            ROWS | ROWS_AS_A_MODE => Places::Rows(LayoutInRows::new(RowsDescription {
                width,
                height,
                depth,
                level_count,
                element_byte_count,
                texels_along_an_element,
            })?),
            number if is_volume && number.checked_sub(NAMES_A_MODE).is_some_and(|mode| mode < 16) => {
                let mode = VolumeMode::of_the_consoles_number(number as u8).ok_or(NoLayout::Layout(number))?;
                let description =
                    VolumeDescription { width, height, depth, level_count, element_byte_count, texels_along_an_element, mode };
                Places::DeepBlocks(VolumeLayout::new(description)?)
            }
            // The blocks of a volume in the modes from 16 on are flat.
            number => {
                let mode = number.checked_sub(NAMES_A_MODE).and_then(plain_mode);
                let (mode, are_exact) = mode.ok_or(NoLayout::Layout(number))?;
                let layout =
                    TiledLayout::new(TiledDescription { width, height, level_count, element_byte_count, texels_along_an_element, mode })?;
                Places::Blocks { layout, are_exact }
            }
        };
        Ok(Self {
            places,
            begins,
            level_count,
            layer_count,
            depth,
            element_byte_count,
            width: width.div_ceil(texels_along_an_element),
            height: height.div_ceil(texels_along_an_element),
        })
    }

    pub fn level_count(&self) -> u32 {
        self.level_count
    }

    pub fn element_byte_count(&self) -> u32 {
        self.element_byte_count
    }

    /// The bytes that hold all levels: of a layer, and of a slice of a volume whose slices lie
    /// apart.
    pub fn bytes_of_a_layer(&self) -> u64 {
        match &self.places {
            Places::Rows(layout) => layout.chain_byte_count(),
            Places::Blocks { layout, .. } => layout.byte_count(),
            Places::DeepBlocks(layout) => layout.byte_count(),
        }
    }

    fn byte_count(&self) -> u64 {
        let slices = if matches!(self.places, Places::DeepBlocks(_)) { 1 } else { self.depth };
        self.bytes_of_a_layer() * u64::from(self.layer_count * slices)
    }

    fn alignment(&self) -> u64 {
        match &self.places {
            Places::Rows(_) => 256,
            Places::Blocks { layout, .. } => layout.block_byte_count(),
            // No volume has stencil.
            Places::DeepBlocks(_) => TILE,
        }
    }

    pub fn layer_count(&self) -> u32 {
        self.layer_count
    }

    /// The elements a level is given room for along a side.
    fn room(&self, elements_of_level_0: u32, level: u32) -> u32 {
        elements_of_level_0.div_ceil(1 << level)
    }

    /// Nothing for a volume in deep blocks: no level of it lies in one piece.
    pub fn level(&self, level: u32) -> Option<Level> {
        let of = self.level_in_a_layer(level)?;
        Some(Level { byte_offset: self.begins + of.byte_offset, ..of })
    }

    fn level_in_a_layer(&self, level: u32) -> Option<Level> {
        match &self.places {
            Places::Rows(layout) => {
                let row_byte_count = (self.room(self.width, level) * self.element_byte_count).next_multiple_of(256);
                // The count from this level on ends with its last element.
                let of = layout.level(level)?;
                let up_to_the_last = u64::from(of.height - 1) * u64::from(row_byte_count) + u64::from(of.width * self.element_byte_count);
                let byte_offset = layout.byte_count_from(level)? - up_to_the_last;
                let byte_count = u64::from(row_byte_count) * u64::from(self.room(self.height, level));
                Some(Level { byte_offset, byte_count, row_byte_count })
            }
            Places::Blocks { layout, .. } => {
                let of = layout.level(level)?;
                let (byte_offset, end) = (of.byte_offset(), layout.byte_count_from(level)?);
                let row_byte_count = of.blocks_across() * layout.block_width() * self.element_byte_count;
                Some(Level { byte_offset, byte_count: end - byte_offset, row_byte_count })
            }
            Places::DeepBlocks(_) => None,
        }
    }

    /// Nothing for a texture whose blocks are no tiles.
    pub fn tiles(&self) -> Option<Tiles> {
        let Places::Blocks { layout, .. } = &self.places else {
            return None;
        };
        if layout.block_byte_count() != TILE {
            return None;
        }
        let texels = layout.description().texels_along_an_element;
        let own_count = layout.first_level_of_the_tail();
        Some(Tiles {
            count: (self.bytes_of_a_layer() / TILE) as u32 * self.layer_count,
            width: layout.block_width() * texels,
            height: layout.block_height() * texels,
            own_count,
            shared_count: self.level_count - own_count,
        })
    }

    /// Of a level with tiles of its own.
    pub fn tiles_of(&self, level: u32, layer: u32) -> Option<TilesOfALevel> {
        let tiles = self.tiles().filter(|tiles| level < tiles.own_count)?;
        let Level { byte_offset, byte_count, .. } = self.level_in_a_layer(level)?;
        let Places::Blocks { layout, .. } = &self.places else {
            return None;
        };
        let across = layout.level(level)?.blocks_across();
        Some(TilesOfALevel {
            across,
            down: (byte_count / TILE) as u32 / across,
            first: layer * (tiles.count / self.layer_count) + (byte_offset / TILE) as u32,
        })
    }

    /// Where an element of `level` begins; `slice` is a layer, or a slice of a volume.
    pub fn offset_of(&self, level: u32, slice: u32, x: u32, y: u32) -> Result<u64, NotCopied> {
        let first = self.begins + u64::from(slice) * self.bytes_of_a_layer();
        match &self.places {
            Places::Rows(_) => {
                let Level { byte_offset, row_byte_count, .. } = self.level_in_a_layer(level).ok_or(NotCopied::NoSuchLevel)?;
                Ok(first + byte_offset + u64::from(y) * u64::from(row_byte_count) + u64::from(x * self.element_byte_count))
            }
            Places::Blocks { are_exact: false, .. } => Err(NotCopied::PlacesNotKnown),
            Places::Blocks { layout, .. } => Ok(first + layout.byte_offset_of(layout.level(level).ok_or(NotCopied::NoSuchLevel)?, x, y)),
            Places::DeepBlocks(layout) => Ok(layout.byte_offset_of(layout.level(level).ok_or(NotCopied::NoSuchLevel)?, x, y, slice)),
        }
    }

    /// Puts the rows of one level to their places: `put(offset in the texture, offset in the
    /// rows, bytes)` for each piece. `row_byte_count` is from one row of elements to the next,
    /// `slice_byte_count` from one slice of a volume to the next.
    pub fn place_rows(
        &self,
        level: u32,
        layer: u32,
        row_byte_count: u32,
        slice_byte_count: u32,
        mut put: impl FnMut(u64, u64, usize),
    ) -> Result<(), NotCopied> {
        if let Places::DeepBlocks(layout) = &self.places {
            let of = layout.level(level).ok_or(NotCopied::NoSuchLevel)?;
            let element = self.element_byte_count;
            for z in 0..of.depth {
                for y in 0..of.height {
                    let row = u64::from(z) * u64::from(slice_byte_count) + u64::from(y) * u64::from(row_byte_count);
                    for x in 0..of.width {
                        put(layout.byte_offset_of(of, x, y, z), row + u64::from(x * element), element as usize);
                    }
                }
            }
            return Ok(());
        }
        // The slices of any other volume lie one behind the other as layers do.
        for slice in 0..(self.depth >> level).max(1) {
            let from = u64::from(slice) * u64::from(slice_byte_count);
            self.place_rows_of_a_layer(level, layer + slice, row_byte_count, |to, row, count| put(to, from + row, count))?;
        }
        Ok(())
    }

    fn place_rows_of_a_layer(
        &self,
        level: u32,
        layer: u32,
        row_byte_count: u32,
        mut put: impl FnMut(u64, u64, usize),
    ) -> Result<(), NotCopied> {
        let first = self.begins + u64::from(layer) * self.bytes_of_a_layer();
        let element = u64::from(self.element_byte_count);
        match &self.places {
            Places::Rows(layout) => {
                let of = layout.level(level).ok_or(NotCopied::NoSuchLevel)?;
                let Level { byte_offset, row_byte_count: from_row_to_row, .. } =
                    self.level_in_a_layer(level).ok_or(NotCopied::NoSuchLevel)?;
                for y in 0..u64::from(of.height) {
                    let place = first + byte_offset + y * u64::from(from_row_to_row);
                    put(place, y * u64::from(row_byte_count), of.width as usize * element as usize);
                }
            }
            Places::Blocks { are_exact: false, .. } | Places::DeepBlocks(_) => return Err(NotCopied::PlacesNotKnown),
            Places::Blocks { layout, .. } => {
                let of = layout.level(level).ok_or(NotCopied::NoSuchLevel)?;
                for y in 0..of.height {
                    for x in 0..of.width {
                        let from = u64::from(y) * u64::from(row_byte_count) + u64::from(x) * element;
                        put(first + layout.byte_offset_of(of, x, y), from, element as usize);
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RGBA8: u32 = 28;

    fn described(width: u32, height: u32, layers: u32, levels: u32, layout: u32) -> ResourceDescription {
        ResourceDescription { words: [3, 0, 0, 0, width, 0, height, layers | levels << 16, RGBA8, 1, 0, layout, 0, 0] }
    }

    fn one_plane(description: &ResourceDescription) -> Result<TextureLayout, NoLayout> {
        TextureLayout::of_each_plane(description).map(|mut planes| planes.remove(0))
    }

    /// Rows and slices with room between them, as the game's need not be without any.
    #[test]
    fn a_volume_put_to_its_places_is_read_back_by_the_layers_own_rules() {
        const FROM_ROW_TO_ROW: usize = 16 * 4 + 12;
        const FROM_SLICE_TO_SLICE: usize = FROM_ROW_TO_ROW * 10 + 8;
        for (mode, number) in [(VolumeMode::Blocks4Kib, 5), (VolumeMode::Blocks64Kib, 9)] {
            for level in 0..5 {
                let mut description = described(33, 20, 17, 5, NAMES_A_MODE | number);
                description.words[0] = 4;
                let layout = one_plane(&description).unwrap();
                let [width, height, depth] = [33_usize, 20, 17].map(|side| (side >> level).max(1));
                let (row, slice) = (FROM_ROW_TO_ROW * 3, FROM_SLICE_TO_SLICE * 6);
                let rows: Vec<u8> = (0..slice * depth).map(|place| (place * 31 >> 3) as u8).collect();
                let mut memory = vec![0; layout.byte_count() as usize];
                let put = |to: u64, from: u64, count: usize| {
                    memory[to as usize..][..count].copy_from_slice(&rows[from as usize..][..count]);
                };
                layout.place_rows(level, 0, row as u32, slice as u32, put).unwrap();
                let rules = VolumeLayout::new(VolumeDescription {
                    width: 33,
                    height: 20,
                    depth: 17,
                    level_count: 5,
                    element_byte_count: 4,
                    texels_along_an_element: 1,
                    mode,
                });
                let mut read = vec![0; width * height * depth * 4];
                rules.unwrap().untile_level(level, &memory, &mut read).unwrap();
                for (index, texel) in read.chunks_exact(4).enumerate() {
                    let (x, y, z) = (index % width, index / width % height, index / width / height);
                    assert_eq!(texel, &rows[z * slice + y * row + x * 4..][..4], "{mode:?}, level {level}, {x} {y} {z}");
                }
            }
        }
    }

    #[test]
    fn the_slices_of_a_volume_in_rows_lie_apart_by_all_levels() {
        let mut description = described(16, 4, 4, 2, ROWS);
        description.words[0] = 4;
        let layout = one_plane(&description).unwrap();
        assert_eq!((layout.bytes_of_a_layer(), layout.byte_count()), (256 * 6, 256 * 6 * 4));
        let mut places = Vec::new();
        layout.place_rows(1, 0, 32, 64, |to, from, count| places.push((to, from, count))).unwrap();
        assert_eq!(places, [(0, 0, 32), (256, 32, 32), (1536, 64, 32), (1792, 96, 32)]);
    }

    #[test]
    fn a_texel_asked_for_alone_lies_where_its_row_puts_it() {
        let mut volume = described(33, 20, 9, 3, NAMES_A_MODE | 5);
        volume.words[0] = 4;
        for description in [described(33, 20, 3, 3, ROWS), described(33, 20, 3, 3, NAMES_A_MODE | 9), volume] {
            let layout = one_plane(&description).unwrap();
            let (level, slice, x, y) = (1, 2, 13, 7);
            let is_volume = description.words[0] == 4;
            let (layer, before) = if is_volume { (0, slice * 1000) } else { (slice, 0) };
            let in_the_rows = u64::from(before + y * 100 + x * 4);
            let mut place = None;
            layout
                .place_rows(level, layer, 100, 1000, |to, from, count| {
                    if (from..from + count as u64).contains(&in_the_rows) {
                        place = Some(to + in_the_rows - from);
                    }
                })
                .unwrap();
            assert_eq!(Some(layout.offset_of(level, slice, x, y).unwrap()), place);
        }
    }

    #[test]
    fn stencil_is_a_plane_of_bytes_behind_the_first() {
        let mut description = described(256, 256, 1, 1, NAMES_A_MODE | 9);
        description.words[8] = 20;
        let planes = TextureLayout::of_each_plane(&description).unwrap();
        let levels: Vec<_> = planes.iter().map(|plane| plane.level(0).unwrap()).collect();
        let of_stencil = Level { byte_offset: 4 * TILE, byte_count: TILE, row_byte_count: 256 };
        assert_eq!(levels, [Level { byte_offset: 0, byte_count: 4 * TILE, row_byte_count: 1024 }, of_stencil]);
    }

    #[test]
    fn rows_put_to_their_places_are_read_back_by_the_layers_own_rules() {
        let description = described(100, 60, 2, 3, BLOCKS_OF_4_KIB);
        let layout = one_plane(&description).unwrap();
        let mut memory = vec![0; (layout.bytes_of_a_layer() * 2) as usize];
        let rows: Vec<u8> = (0..50 * 30 * 4_u32).map(|place| (place.wrapping_mul(31) >> 3) as u8).collect();
        let put = |to: u64, from: u64, count: usize| {
            memory[to as usize..][..count].copy_from_slice(&rows[from as usize..][..count]);
        };
        layout.place_rows(1, 1, 50 * 4, 0, put).unwrap();
        let Places::Blocks { layout, .. } = &layout.places else { unreachable!() };
        let mut read = vec![0; rows.len()];
        layout.untile_level_of_a_layer(1, 1, &memory, &mut read).unwrap();
        assert!(read == rows);
    }

    #[test]
    fn levels_in_rows_end_where_the_next_larger_begins() {
        let layout = one_plane(&described(100, 60, 1, 3, ROWS)).unwrap();
        let level = |number| layout.level(number).unwrap();
        assert_eq!(level(2), Level { byte_offset: 0, byte_count: 256 * 15, row_byte_count: 256 });
        assert_eq!(level(1), Level { byte_offset: 256 * 15, byte_count: 256 * 30, row_byte_count: 256 });
        assert_eq!(level(0), Level { byte_offset: 256 * 45, byte_count: 512 * 60, row_byte_count: 512 });
        assert_eq!(layout.bytes_of_a_layer(), 256 * 45 + 512 * 60);
    }

    #[test]
    fn the_small_levels_share_the_first_tile() {
        // 512 by 512 texels of four bytes: 16 tiles of 128 by 128, then four, then the rest.
        let layout = one_plane(&described(512, 512, 2, 10, NAMES_A_MODE | 9)).unwrap();
        let tiles = layout.tiles().unwrap();
        assert_eq!(tiles, Tiles { count: 2 * 22, width: 128, height: 128, own_count: 3, shared_count: 7 });
        assert_eq!(layout.tiles_of(2, 0), Some(TilesOfALevel { across: 1, down: 1, first: 1 }));
        assert_eq!(layout.tiles_of(1, 0), Some(TilesOfALevel { across: 2, down: 2, first: 2 }));
        assert_eq!(layout.tiles_of(0, 1), Some(TilesOfALevel { across: 4, down: 4, first: 22 + 6 }));
        assert_eq!(layout.tiles_of(3, 0), None);
    }

    #[test]
    fn blocks_of_the_gpus_own_are_sized_and_not_filled() {
        let layout = one_plane(&described(512, 512, 1, 1, BLOCKS_OF_TARGETS)).unwrap();
        assert_eq!(layout.tiles().unwrap().count, 16);
        assert_eq!(layout.place_rows(0, 0, 2048, 0, |_, _, _| ()), Err(NotCopied::PlacesNotKnown));
        assert_eq!(one_plane(&described(512, 512, 1, 1, 0x103)).err(), Some(NoLayout::Layout(0x103)));
    }
}
