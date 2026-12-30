//! Textures programs on the GPU write, the game's own code then reads, and Metal cannot lay on
//! the game's memory (`super::textures_on_the_games_memory` has all others): the two volumes the
//! game asks for in rows. What a program writes stays in the layer's texture until it is
//! brought back.
//!
//! - **When it is copied:** every run of dispatches that writes one ends with a copy of it into
//!   a buffer of the layer's own (`super::compute_pass`).
//! - **When and how they land:** once the list has run and before a fence behind it is paid,
//!   laid out as the console's GPU would have (`super::rows_read_back`).
//!
//! NOT COVERED: what a draw, a clear or a copy of the game's writes into such a texture.
//! Refused by name: a layout the layer cannot put texels back into (`LayoutOfATexture`).
use super::rows_read_back::{GoesTo, PartInTheBuffer, RowsToWrite};
use crate::pass::bound::ResourceObject;
use crate::platform::resource_description::{Dimension, FLAG_WRITTEN_BY_PROGRAMS, ResourceDescription};
use crate::platform::resource_memory::{LayoutOfATexture, asks_for_rows, element_of};
use crate::platform::resource_object::SaidOfAResource;
use crate::platform::start::started;
use crate::report::{StageReport, count_name_kept_once};
use crate::resources::texture::Format;
use crate::translation::target_formats::texels_are_the_consoles_bytes;
use crate::translation::target_textures::TargetKind;
use graphics_layer_metal::list::{Barrier, BarrierScope, BoxBytes, BufferBytes, Command, TextureLevel};
use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::stages::{Stages, Visibility};
use graphics_layer_metal::target_texture::StorageMode;
use std::collections::BTreeMap;
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Where the bytes of a texture go in the game's memory, and how a buffer holds them before.
#[derive(Clone, Debug)]
struct ReadByTheCpu {
    of_the_layer: TextureHandle,
    memory_address: usize,
    layout: Arc<LayoutOfATexture>,
    parts: Arc<[PartInTheBuffer]>,
    is_a_volume: bool,
    byte_count_in_the_buffer: u64,
}

#[derive(Default)]
struct Book {
    /// By the game's texture; nothing for one that was refused.
    textures: BTreeMap<usize, Option<ReadByTheCpu>>,
    counts: HashMap<String, u64>,
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);
/// Whether the book holds a texture: asked at every dispatch.
static HOLDS_ONE: AtomicBool = AtomicBool::new(false);

fn with_the_book<Answer>(then: impl FnOnce(&mut Book) -> Answer) -> Answer {
    let mut book: MutexGuard<'_, Option<Book>> = BOOK.lock().unwrap_or_else(PoisonError::into_inner);
    then(book.get_or_insert_default())
}

/// The layout of the texture's bytes and where each of its parts stands in a buffer, one
/// behind the other without gaps.
fn laid_out(description: &ResourceDescription) -> Result<(LayoutOfATexture, Vec<PartInTheBuffer>, u64), &'static str> {
    if description.flags() & FLAG_WRITTEN_BY_PROGRAMS == 0 {
        return Err("NO PROGRAM WRITES IT");
    }
    if !u8::try_from(description.format()).is_ok_and(|format| texels_are_the_consoles_bytes(Format(format))) {
        return Err("ITS TEXELS ARE NOT THE CONSOLE'S BYTES");
    }
    let layout = LayoutOfATexture::of(description).ok_or("NOT IN A LAYOUT THE LAYER PUTS TEXELS INTO")?;
    let element = element_of(description.format()).ok_or("NO ELEMENT OF ITS FORMAT")?;
    let width = u32::try_from(description.width()).map_err(|_| "TOO WIDE")?;
    let is_a_volume = description.dimension() == Some(Dimension::Volume);
    let mut parts = Vec::new();
    let mut byte_count = 0;
    for level in 0..description.level_count() {
        let size = [(width >> level).max(1), (description.height() >> level).max(1)];
        let of_a_level = description.depth_or_layer_count();
        let chain_count = if is_a_volume { (of_a_level >> level).max(1) } else { of_a_level };
        for chain in 0..chain_count {
            let part = PartInTheBuffer {
                level,
                chain,
                size,
                first_byte: byte_count,
                row_byte_count: size[0] * element.byte_count,
            };
            byte_count += part.byte_count();
            parts.push(part);
        }
    }
    Ok((layout, parts, byte_count))
}

fn shape_of(description: &ResourceDescription) -> String {
    format!(
        "{:?} {} by {} by {}, {} levels, format {}, layout {:#x}, flags {:#x}",
        description.dimension(),
        description.width(),
        description.height(),
        description.depth_or_layer_count(),
        description.level_count(),
        description.format(),
        description.layout(),
        description.flags()
    )
}

/// The layer made its texture for `texture` of the game's, with memory of its own; `said` is
/// what its object of the device says.
pub(super) fn a_texture_stands(texture: ResourceObject, kind: TargetKind, said: SaidOfAResource) {
    a_texture_is_given_back(texture);
    if kind != TargetKind::Depth && asks_for_rows(&said.description) {
        is_read_by_the_cpu(texture, said);
    }
}

/// Whether what programs write into `texture` is copied out behind them.
pub(super) fn is_copied_out(texture: ResourceObject) -> bool {
    HOLDS_ONE.load(Ordering::Acquire) && with_the_book(|book| matches!(book.textures.get(&texture.0), Some(Some(_))))
}

/// The game locks `texture`, which the GPU writes, for the CPU: what was copied out of it and
/// has run is in its bytes when this returns. `said`: what its object of the device says, for
/// the row of one the layer brings nothing back of.
pub(super) fn a_texture_is_locked(texture: ResourceObject, said: impl FnOnce() -> SaidOfAResource) {
    if is_copied_out(texture) {
        return super::rows_read_back::write_those_whose_lists_have_run();
    }
    let made = super::target_textures_of_the_layer::made_for(texture);
    if made.is_none_or(|(_, made)| made.making.storage_mode == StorageMode::Private) {
        let row = format!("LOCKED FOR THE CPU, WHICH FINDS NOTHING OF THE GPU'S: {}", shape_of(&said().description));
        with_the_book(|book| *book.counts.entry(row).or_default() += 1);
    }
}

fn is_read_by_the_cpu(texture: ResourceObject, said: SaidOfAResource) {
    let description = said.description;
    let read = super::target_textures_of_the_layer::made_for(texture)
        .ok_or("THE LAYER HAS NO TEXTURE FOR IT")
        .and_then(|(of_the_layer, _)| laid_out(&description).map(|laid_out| (of_the_layer, laid_out)));
    let shape = shape_of(&description);
    with_the_book(|book| {
        let (row, read) = match read {
            Ok((of_the_layer, (layout, parts, byte_count_in_the_buffer))) => (
                format!("read back: {shape}"),
                Some(ReadByTheCpu {
                    of_the_layer,
                    memory_address: said.address as usize,
                    layout: Arc::new(layout),
                    parts: parts.into(),
                    is_a_volume: description.dimension() == Some(Dimension::Volume),
                    byte_count_in_the_buffer,
                }),
            ),
            Err(why) => (format!("NOT READ BACK, {why}: {shape}"), None),
        };
        *book.counts.entry(row).or_default() += 1;
        HOLDS_ONE.fetch_or(read.is_some(), Ordering::Release);
        book.textures.insert(texture.0, read);
    });
}

/// The game gives `texture` back: nothing is copied out of it from now on.
pub(super) fn a_texture_is_given_back(texture: ResourceObject) {
    if HOLDS_ONE.load(Ordering::Acquire) {
        with_the_book(|book| book.textures.remove(&texture.0));
    }
}

/// Of the textures copied out, those a dispatch writes through the views `numbers` names: the
/// number of a view says itself whether its texture is one. `numbers` is asked for only where
/// there is any.
pub(super) fn written_through(numbers: impl FnOnce() -> Vec<u64>) -> Vec<ResourceObject> {
    if !HOLDS_ONE.load(Ordering::Acquire) {
        return Vec::new();
    }
    let mut numbers = numbers();
    numbers.retain(|number| super::views_of_target_textures::is_of_a_texture_copied_out(*number));
    if numbers.is_empty() {
        return Vec::new();
    }
    super::views_of_target_textures::textures_of_the_numbers(&numbers)
}

/// The copies out of one texture at the end of a run, and what they write.
pub(super) struct CopiedOut {
    pub texture: ResourceObject,
    pub commands: Vec<Command>,
    pub to_write: RowsToWrite,
}

fn copies(read: &ReadByTheCpu, buffer: BufferBytes) -> Vec<Command> {
    let wait = Command::Barrier(Barrier {
        scope: BarrierScope::EncoderToEncoder,
        after_stages: Stages::DISPATCH,
        before_stages: Stages::BLIT,
        visibility: Visibility::Device,
    });
    let part = |of: &PartInTheBuffer| Command::CopyTextureToBuffer {
        source: TextureLevel {
            texture: read.of_the_layer,
            slice: if read.is_a_volume { 0 } else { of.chain },
            mip_level: of.level,
        },
        source_origin: [0, 0, if read.is_a_volume { of.chain } else { 0 }],
        size: [of.size[0], of.size[1], 1],
        target: BoxBytes {
            bytes: BufferBytes {
                first_byte: buffer.first_byte + of.first_byte,
                ..buffer
            },
            row_byte_count: of.row_byte_count,
            image_byte_count: of.byte_count() as u32,
        },
    };
    std::iter::once(wait).chain(read.parts.iter().map(part)).collect()
}

/// The copies out of `texture` as it is behind the dispatches of a run; nothing where the
/// game gave it back meanwhile or the device has no buffer for them (counted).
pub(super) fn copied_out(texture: ResourceObject) -> Option<CopiedOut> {
    let read = with_the_book(|book| book.textures.get(&texture.0).cloned())??;
    let library = started()?.queue.library();
    let made = || library.make_shared_buffer(read.byte_count_in_the_buffer).map(|made| (made.handle, made.bytes.as_ptr() as usize));
    let Some((buffer, bytes)) = super::rows_read_back::a_spare_buffer(read.byte_count_in_the_buffer).or_else(made) else {
        with_the_book(|book| {
            *book
                .counts
                .entry("NOT READ BACK, THE DEVICE GAVE NO BUFFER".to_string())
                .or_default() += 1
        });
        return None;
    };
    let commands = copies(
        &read,
        BufferBytes {
            buffer,
            first_byte: 0,
        },
    );
    with_the_book(|book| *book.counts.entry("copies out behind a run of dispatches".to_string()).or_default() += 1);
    Some(CopiedOut {
        texture,
        commands,
        to_write: RowsToWrite {
            buffer,
            written_by_the_list: bytes,
            goes_to: GoesTo::ATextureOfTheGpu {
                memory: read.memory_address,
                layout: read.layout,
                parts: read.parts,
            },
        },
    })
}

pub fn report() -> StageReport {
    let mut counts: Vec<(&'static str, u64)> = with_the_book(|book| {
        let counts = book.counts.iter();
        counts.map(|(row, count)| (count_name_kept_once(row.clone()), *count)).collect()
    });
    counts.sort_unstable();
    StageReport {
        name: "textures_the_cpu_reads".to_string(),
        counts,
        first_difference: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat texture programs write, in the small blocks the game names for one.
    fn described(width: u32, height: u32, level_count: u32, format: u32, layout: u32) -> ResourceDescription {
        const FLAT: u32 = 3;
        const WRITTEN_BY_PROGRAMS: u32 = 4;
        let layers_and_levels = 1 | level_count << 16;
        ResourceDescription {
            words: [
                FLAT,
                0,
                0,
                0,
                width,
                0,
                height,
                layers_and_levels,
                format,
                1,
                0,
                layout,
                WRITTEN_BY_PROGRAMS,
                0,
            ],
        }
    }

    #[test]
    fn the_parts_stand_one_behind_the_other_in_the_buffer() {
        let (_, levels, byte_count) = laid_out(&described(64, 64, 2, 16, 0x102)).unwrap();
        let places: Vec<_> = levels
            .iter()
            .map(|of| (of.level, of.size, of.first_byte, of.row_byte_count))
            .collect();
        assert_eq!(places, [(0, [64, 64], 0, 512), (1, [32, 32], 64 * 512, 256)]);
        assert_eq!(byte_count, 64 * 512 + 32 * 256);
    }

    #[test]
    fn what_cannot_be_laid_out_is_refused() {
        // Modes from 16 on need the GPU's own configuration; 86 is kept in other bytes.
        for (format, layout) in [(41, 0x11b), (86, 0x102)] {
            assert!(laid_out(&described(256, 256, 1, format, layout)).is_err());
        }
    }

    #[test]
    fn every_level_is_copied_behind_the_dispatches() {
        let (layout, levels, byte_count_in_the_buffer) = laid_out(&described(64, 64, 2, 16, 0x102)).unwrap();
        let read = ReadByTheCpu {
            of_the_layer: TextureHandle(7),
            memory_address: 0,
            layout: Arc::new(layout),
            parts: levels.into(),
            is_a_volume: false,
            byte_count_in_the_buffer,
        };
        let commands = copies(
            &read,
            BufferBytes {
                buffer: graphics_layer_metal::list::BufferHandle(9),
                first_byte: 0,
            },
        );
        assert!(matches!(
            commands[0],
            Command::Barrier(Barrier {
                after_stages: Stages::DISPATCH,
                before_stages: Stages::BLIT,
                ..
            })
        ));
        assert_eq!(commands.len(), 3);
        assert!(matches!(
            commands[2],
            Command::CopyTextureToBuffer {
                size: [32, 32, 1],
                target: BoxBytes { row_byte_count: 256, .. },
                ..
            }
        ));
    }
}
