//! A texture of sga that the GPU writes (a colour target, a texture programs write, or both;
//! a depth target), described as the texture Metal would be asked for: its usage and where
//! its memory is. Format and extent are not here (`target_views`, `resources::texture`).
//!
//! The rule, from what the game says of a texture and what Metal must be told when one is
//! made:
//!
//! - **render target**: the game says it; Metal's render target, then and only then.
//! - **written by programs**: the game says it; Metal's shader write, then and only then.
//!   A format Metal lets no program write is refused. A texture of 32-bit whole numbers that
//!   programs write is also told for atomic operations: the translated programs may do them
//!   on such a texture, and Metal must be told when the texture is made.
//! - A texture the game says neither of is refused here: nothing on the GPU writes it.
//! - **one row of texels**: made as a flat texture one row high. The translated programs
//!   read a row of texels as a flat texture (`platform/records_said.rs` gives its views that
//!   shape for the same reason), so Metal's type of one row would be the wrong type in their
//!   argument tables.
//! - **a volume**: rows, columns and depth, made as Metal's volume. A pass draws into one
//!   slice of its depth or, layered, into the slices from the first (`pass::render_run`
//!   counts a volume's depth as its layers; Metal's attachment names the slice).
//! - **read by programs**: always. The game has no word that keeps a texture from being
//!   read, and what a pass draws is read by a later one.
//! - **seen in another format**: a texture of 32-bit whole numbers that programs write. No
//!   program writes the format of three floats with one exponent, so the game writes its bits
//!   as a whole number and reads the same texture in that format. Metal compresses no texture
//!   that is told so (measured, `prototypes/metal-experiments/compress.m`), so no other is; the sRGB form of a
//!   texture's own format needs no telling. NOT PROVED for all of the game: in the drives so
//!   far no other pair of formats was asked for (`live::target_textures_of_the_layer` counts
//!   them, and a view that cannot be made is counted as refused).
//! - **samples**: as many a texel as the game's table has for the texture's mode. Metal has
//!   a texture of 2, 4 or 8 samples with one mip that draws alone write, so more mips, or
//!   programs writing it, are refused, and so is a mode the table has no count for.
//! - **memory**: the GPU's alone, for a texture whose memory is the GPU's. A texture that is
//!   plain memory for the CPU is refused.
//!
//! A texture the game also says is a depth target is refused: depth targets are not
//! described yet. WRITTEN DOWN, NOT DERIVED: that a texture of the GPU's memory is never read
//! by the CPU in place. Nothing read says so; a texture for which it fails must stay out.
use crate::resources::texture::{SampleMode, TextureFacts, TextureKind};
use crate::resources::texture_memory::TextureMemory;
use crate::resources::texture_origin::WorkOfTheGpu;
use crate::translation::target_formats::{pixel_format_of_a_colour_target, pixel_format_of_a_depth_target};
use graphics_layer_metal::pixel_format::{ColourPixelFormat, TargetPixelFormat};
use graphics_layer_metal::target_texture::{StorageMode, TargetTextureDescription, TargetTextureMaking, TextureUsage};
use graphics_layer_metal::texture_view::ViewTextureType;

/// Why a texture of sga has no description as a colour target made by the layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TextureNotMade {
    PlainMemoryForTheCpu,
    NotSaidToBeARenderTarget,
    SaidToBeADepthTargetToo,
    /// The game says programs write it, and Metal lets no program write its format; by sga's
    /// number of the format.
    ProgramsCannotWriteTheFormat(u8),
    /// The game says neither that it is a target nor that programs write it.
    NothingOnTheGpuWritesIt,
    /// A depth target of a kind without layers of rows and columns; by sga's number.
    KindOfTexture(u8),
    /// More than one sample a texel in a form Metal has no texture of (several mips, written
    /// by programs, a volume, a count that is not 2, 4 or 8) or of a mode the game's table has
    /// no count for; by sga's number of the mode.
    Multisampled(u8),
    /// The format has no line in the table of colour targets; by sga's number.
    Format(u8),
    /// The format has no line among those of depth targets; by sga's number.
    DepthFormat(u8),
}

/// The whole texture the layer would make for a texture of sga in a colour format that the
/// GPU writes: a colour target, a texture programs write, or both; of rows and columns, or a
/// volume; one sample a texel, in a format of the table. Everything
/// else is refused with what it was.
pub fn colour_texture_the_gpu_writes(
    texture: &TextureFacts,
    samples: SamplesOfATexel,
    work: WorkOfTheGpu,
    memory: TextureMemory,
) -> Result<TargetTextureDescription, TextureNotMade> {
    if memory != TextureMemory::OfTheGpu {
        return Err(TextureNotMade::PlainMemoryForTheCpu);
    }
    if !work.render_target && !work.written_by_programs {
        return Err(TextureNotMade::NothingOnTheGpuWritesIt);
    }
    if work.depth_target {
        return Err(TextureNotMade::SaidToBeADepthTargetToo);
    }
    let texture_type = match texture.kind {
        TextureKind::Flat | TextureKind::SingleRow => type_of_a_flat_texture(texture),
        TextureKind::Volume => ViewTextureType::Volume,
    };
    let sample_count = sample_count_metal_has(texture, samples, work.written_by_programs)?;
    let pixel_format = pixel_format_of_a_colour_target(texture.format).map_err(|_| TextureNotMade::Format(texture.format.0))?;
    if work.written_by_programs && !pixel_format.programs_may_write() {
        return Err(TextureNotMade::ProgramsCannotWriteTheFormat(texture.format.0));
    }
    let mut usage = TextureUsage::SHADER_READ;
    if work.render_target {
        usage = usage.with(TextureUsage::RENDER_TARGET);
    }
    if work.written_by_programs {
        usage = usage.with(TextureUsage::SHADER_WRITE);
        if pixel_format.may_have_atomic_operations() {
            usage = usage.with(TextureUsage::SHADER_ATOMIC);
        }
        if pixel_format == ColourPixelFormat::R32Uint {
            usage = usage.with(TextureUsage::PIXEL_FORMAT_VIEW);
        }
    }
    Ok(TargetTextureDescription {
        pixel_format: TargetPixelFormat::Colour(pixel_format),
        texture_type,
        width: texture.width,
        height: texture.height,
        depth: texture.depth,
        layer_count: texture.layer_count,
        mip_count: texture.mip_count,
        sample_count,
        making: TargetTextureMaking {
            usage,
            storage_mode: StorageMode::Private,
        },
    })
}

/// The samples of a texel the game's table has for a texture's mode (`resources::texture::sample_count`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SamplesOfATexel(pub u32);

/// The count Metal is asked for: one, or the game's where Metal has such a texture.
fn sample_count_metal_has(texture: &TextureFacts, samples: SamplesOfATexel, written_by_programs: bool) -> Result<u32, TextureNotMade> {
    let (SampleMode(mode), SamplesOfATexel(count)) = (texture.sample_mode, samples);
    let has_one = mode == 0 && count == 1;
    let has_several =
        mode != 0 && matches!(count, 2 | 4 | 8) && texture.kind == TextureKind::Flat && texture.mip_count == 1 && !written_by_programs;
    if has_one || has_several {
        Ok(count)
    } else {
        Err(TextureNotMade::Multisampled(mode))
    }
}

fn type_of_a_flat_texture(texture: &TextureFacts) -> ViewTextureType {
    match texture.layer_count {
        1 => ViewTextureType::Flat,
        _ => ViewTextureType::FlatArray,
    }
}

/// Which of the kinds of target the layer makes a texture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TargetKind {
    Colour,
    ColourThatProgramsWriteToo,
    WrittenByProgramsAlone,
    Depth,
}

/// The whole texture the layer would make for a texture of sga that the GPU writes, of the
/// kinds it makes: a colour target, a texture programs write, or a depth target in one form.
pub fn target_texture_of_the_layer(
    texture: &TextureFacts,
    samples: SamplesOfATexel,
    work: WorkOfTheGpu,
    memory: TextureMemory,
) -> Result<(TargetKind, TargetTextureDescription), TextureNotMade> {
    if work.depth_target && !work.render_target {
        return depth_target_texture(texture, samples, memory).map(|description| (TargetKind::Depth, description));
    }
    let kind = match (work.render_target, work.written_by_programs) {
        (true, true) => TargetKind::ColourThatProgramsWriteToo,
        (false, true) => TargetKind::WrittenByProgramsAlone,
        _ => TargetKind::Colour,
    };
    colour_texture_the_gpu_writes(texture, samples, work, memory).map(|description| (kind, description))
}

/// The one texture the layer would make for a depth target: in Metal's depth format, drawn
/// to and read by programs.
///
/// - **One form.** Metal lets no program write a depth format, and none is asked to: a depth
///   target the game says programs write is the same one texture. What the game's word means
///   is that views programs write may be made on its planes, and each such view is a texture
///   of numbers of its own for the length of a dispatch (`written_depth_planes`).
/// - **Seen in another format** only with a stencil plane: Metal reads the stencil of such a
///   texture through a view in the format of the stencil alone. A depth texture without one
///   has no other format to be seen in.
pub fn depth_target_texture(
    texture: &TextureFacts,
    samples: SamplesOfATexel,
    memory: TextureMemory,
) -> Result<TargetTextureDescription, TextureNotMade> {
    if memory != TextureMemory::OfTheGpu {
        return Err(TextureNotMade::PlainMemoryForTheCpu);
    }
    if texture.kind != TextureKind::Flat {
        return Err(TextureNotMade::KindOfTexture(texture.kind_number));
    }
    let sample_count = sample_count_metal_has(texture, samples, false)?;
    let pixel_format = pixel_format_of_a_depth_target(texture.format).map_err(|_| TextureNotMade::DepthFormat(texture.format.0))?;
    let drawn_to_and_read = TextureUsage::RENDER_TARGET.with(TextureUsage::SHADER_READ);
    Ok(TargetTextureDescription {
        pixel_format: TargetPixelFormat::Depth(pixel_format),
        texture_type: type_of_a_flat_texture(texture),
        width: texture.width,
        height: texture.height,
        depth: 1,
        layer_count: texture.layer_count,
        mip_count: texture.mip_count,
        sample_count,
        making: TargetTextureMaking {
            usage: match pixel_format.has_a_stencil_plane() {
                true => drawn_to_and_read.with(TextureUsage::PIXEL_FORMAT_VIEW),
                false => drawn_to_and_read,
            },
            storage_mode: StorageMode::Private,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: SamplesOfATexel = SamplesOfATexel(1);

    const TARGET: WorkOfTheGpu = WorkOfTheGpu {
        render_target: true,
        depth_target: false,
        written_by_programs: false,
    };

    fn flat(format: u8, layer_count: u32, sample_mode: u8) -> TextureFacts {
        TextureFacts {
            kind: TextureKind::Flat,
            kind_number: 2,
            format: crate::resources::texture::Format(format),
            width: 640,
            height: 360,
            depth: 1,
            layer_count,
            mip_count: 1,
            sample_mode: SampleMode(sample_mode),
            has_stencil_plane: false,
        }
    }

    #[test]
    fn a_colour_target_is_flat_and_of_one_sample() {
        let made = colour_texture_the_gpu_writes(&flat(10, 1, 0), ONE, TARGET, TextureMemory::OfTheGpu).unwrap();
        assert_eq!(
            (made.texture_type, made.width, made.height, made.layer_count),
            (ViewTextureType::Flat, 640, 360, 1)
        );
        assert_eq!(made.pixel_format.metal_number(), 115);
        assert_eq!(made.making.usage.metal_number(), 0x5);
        assert_eq!(
            target_texture_of_the_layer(&flat(10, 1, 0), ONE, TARGET, TextureMemory::OfTheGpu),
            Ok((TargetKind::Colour, made))
        );
        let layered = colour_texture_the_gpu_writes(&flat(10, 4, 0), ONE, TARGET, TextureMemory::OfTheGpu).unwrap();
        assert_eq!(layered.texture_type, ViewTextureType::FlatArray);
        let refused =
            |texture: &TextureFacts, work| colour_texture_the_gpu_writes(texture, ONE, work, TextureMemory::OfTheGpu).unwrap_err();
        assert_eq!(refused(&flat(10, 1, 3), TARGET), TextureNotMade::Multisampled(3));
        assert_eq!(refused(&flat(200, 1, 0), TARGET), TextureNotMade::Format(200));
        let volume = TextureFacts {
            kind: TextureKind::Volume,
            kind_number: 5,
            ..flat(10, 1, 0)
        };
        let drawn_into =
            colour_texture_the_gpu_writes(&TextureFacts { depth: 32, ..volume }, ONE, TARGET, TextureMemory::OfTheGpu).unwrap();
        assert_eq!(
            (drawn_into.texture_type, drawn_into.depth, drawn_into.making.usage.metal_number()),
            (ViewTextureType::Volume, 32, 0x5)
        );
    }

    #[test]
    fn a_texture_of_samples_is_made_with_the_games_count_where_metal_has_such_a_texture() {
        let of_samples = flat(10, 2, 2);
        let four = SamplesOfATexel(4);
        let made = colour_texture_the_gpu_writes(&of_samples, four, TARGET, TextureMemory::OfTheGpu).unwrap();
        assert_eq!(
            (made.texture_type, made.sample_count, made.mip_count),
            (ViewTextureType::FlatArray, 4, 1)
        );
        let depth = depth_target_texture(&flat(39, 1, 2), four, TextureMemory::OfTheGpu).unwrap();
        assert_eq!((depth.sample_count, depth.pixel_format.metal_number()), (4, 252));
        let refused = |texture: &TextureFacts, samples, work| {
            colour_texture_the_gpu_writes(texture, SamplesOfATexel(samples), work, TextureMemory::OfTheGpu)
        };
        // A mode the table has no count for, a count Metal has none of, several mips, programs writing it.
        assert_eq!(refused(&of_samples, 1, TARGET), Err(TextureNotMade::Multisampled(2)));
        assert_eq!(refused(&of_samples, 16, TARGET), Err(TextureNotMade::Multisampled(2)));
        let with_mips = TextureFacts {
            mip_count: 2,
            ..of_samples
        };
        assert_eq!(refused(&with_mips, 4, TARGET), Err(TextureNotMade::Multisampled(2)));
        let written = WorkOfTheGpu {
            written_by_programs: true,
            ..TARGET
        };
        assert_eq!(refused(&of_samples, 4, written), Err(TextureNotMade::Multisampled(2)));
        // One sample a texel is said by mode zero alone.
        assert_eq!(refused(&flat(10, 1, 0), 4, TARGET), Err(TextureNotMade::Multisampled(0)));
    }

    #[test]
    fn one_row_of_texels_is_a_flat_texture_one_row_high() {
        let one_row = |layer_count| TextureFacts {
            kind: TextureKind::SingleRow,
            kind_number: 0,
            height: 1,
            ..flat(10, layer_count, 0)
        };
        let written = WorkOfTheGpu {
            render_target: false,
            depth_target: false,
            written_by_programs: true,
        };
        let (kind, made) = target_texture_of_the_layer(&one_row(1), ONE, written, TextureMemory::OfTheGpu).unwrap();
        assert_eq!(kind, TargetKind::WrittenByProgramsAlone);
        assert_eq!(
            (made.texture_type, made.width, made.height, made.depth),
            (ViewTextureType::Flat, 640, 1, 1)
        );
        let in_layers = colour_texture_the_gpu_writes(&one_row(4), ONE, TARGET, TextureMemory::OfTheGpu).unwrap();
        assert_eq!(
            (in_layers.texture_type, in_layers.height, in_layers.layer_count),
            (ViewTextureType::FlatArray, 1, 4)
        );
        assert_eq!(
            depth_target_texture(&one_row(1), ONE, TextureMemory::OfTheGpu),
            Err(TextureNotMade::KindOfTexture(0))
        );
    }

    #[test]
    fn a_volume_programs_alone_write_is_metals_volume_as_deep_as_the_games() {
        let volume = TextureFacts {
            kind: TextureKind::Volume,
            kind_number: 3,
            depth: 64,
            mip_count: 3,
            ..flat(10, 1, 0)
        };
        let written = WorkOfTheGpu {
            render_target: false,
            depth_target: false,
            written_by_programs: true,
        };
        let (kind, made) = target_texture_of_the_layer(&volume, ONE, written, TextureMemory::OfTheGpu).unwrap();
        assert_eq!(kind, TargetKind::WrittenByProgramsAlone);
        assert_eq!(
            (
                made.texture_type,
                made.width,
                made.height,
                made.depth,
                made.layer_count,
                made.mip_count
            ),
            (ViewTextureType::Volume, 640, 360, 64, 1, 3)
        );
        assert_eq!(made.making.usage.metal_number(), 0x3);
        // A depth target is never a volume.
        assert_eq!(
            depth_target_texture(&volume, ONE, TextureMemory::OfTheGpu),
            Err(TextureNotMade::KindOfTexture(3))
        );
    }

    #[test]
    fn a_texture_programs_write_is_told_so_with_or_without_being_a_target() {
        let made = |format, render_target| {
            let work = WorkOfTheGpu {
                render_target,
                depth_target: false,
                written_by_programs: true,
            };
            target_texture_of_the_layer(&flat(format, 1, 0), ONE, work, TextureMemory::OfTheGpu)
                .map(|(kind, description)| (kind, description.making.usage.metal_number()))
        };
        assert_eq!(made(10, true), Ok((TargetKind::ColourThatProgramsWriteToo, 0x7)));
        assert_eq!(made(10, false), Ok((TargetKind::WrittenByProgramsAlone, 0x3)));
        // Whole numbers of 32 bits: atomic operations too.
        assert_eq!(made(42, false), Ok((TargetKind::WrittenByProgramsAlone, 0x33)));
        // The sRGB form is written too, and five bits a colour, held in eight; the packed
        // format of four bits a colour is not.
        assert_eq!(made(29, true), Ok((TargetKind::ColourThatProgramsWriteToo, 0x7)));
        assert_eq!(made(86, true), Ok((TargetKind::ColourThatProgramsWriteToo, 0x7)));
        assert_eq!(made(115, true), Err(TextureNotMade::ProgramsCannotWriteTheFormat(115)));
        let nothing = WorkOfTheGpu {
            render_target: false,
            depth_target: false,
            written_by_programs: false,
        };
        assert_eq!(
            target_texture_of_the_layer(&flat(10, 1, 0), ONE, nothing, TextureMemory::OfTheGpu),
            Err(TextureNotMade::NothingOnTheGpuWritesIt)
        );
    }

    const DEPTH: WorkOfTheGpu = WorkOfTheGpu {
        render_target: false,
        depth_target: true,
        written_by_programs: false,
    };

    #[test]
    fn a_depth_target_is_one_texture_in_metals_depth_format() {
        let (kind, made) = target_texture_of_the_layer(&flat(39, 1, 0), ONE, DEPTH, TextureMemory::OfTheGpu).unwrap();
        assert_eq!(kind, TargetKind::Depth);
        assert_eq!((made.pixel_format.metal_number(), made.making.usage.metal_number()), (252, 0x5));
        let with_stencil = depth_target_texture(&flat(19, 4, 0), ONE, TextureMemory::OfTheGpu).unwrap();
        assert_eq!(with_stencil.texture_type, ViewTextureType::FlatArray);
        assert_eq!(
            (with_stencil.pixel_format.metal_number(), with_stencil.making.usage.metal_number()),
            (260, 0x15)
        );
    }

    #[test]
    fn a_depth_target_programs_write_is_the_same_one_texture_and_what_has_no_line_is_refused() {
        let refused = |texture: &TextureFacts| depth_target_texture(texture, ONE, TextureMemory::OfTheGpu).unwrap_err();
        let written = WorkOfTheGpu {
            written_by_programs: true,
            ..DEPTH
        };
        assert_eq!(
            target_texture_of_the_layer(&flat(39, 1, 0), ONE, written, TextureMemory::OfTheGpu),
            target_texture_of_the_layer(&flat(39, 1, 0), ONE, DEPTH, TextureMemory::OfTheGpu)
        );
        assert_eq!(refused(&flat(45, 1, 0)), TextureNotMade::DepthFormat(45));
        assert_eq!(refused(&flat(39, 1, 2)), TextureNotMade::Multisampled(2));
    }
}
