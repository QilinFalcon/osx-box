//! A view programs write on a plane of a depth texture, as the layer has it: a texture of
//! numbers in the format the game itself gives the view, with the plane copied in before the
//! dispatch that names it and back after it, in that dispatch's list. Metal lets no program
//! write a depth format; the depth texture stays one texture and is the newer of the two
//! everywhere but between those two copies (`docs/textures/texture-memory.md`, "The form", b).
//!
//! No program is recognised: every dispatch with such a view in its tables gets both copies,
//! but the one in front where the numbers are known to be what the plane holds
//! (`numbers_hold_the_plane`) and the one behind where nothing was seen to read the plane
//! (`nobody_reads_the_plane`; `live::written_depth_planes` has both rules). A copy is of bytes, a texel a block of as
//! many bytes on both sides, so no number changes on the way.
//!
//! The one depth format the layer keeps in another layout than the game's (16 bits with
//! stencil, kept as floats with stencil: `target_formats`) has its depth plane in floats, so
//! its numbers are floats too and not the 16 bits the game gives the view. A program writes
//! and reads the same number from 0 to 1 through either; what it reads back is not rounded
//! to one of 65,536 as on the console.
//!
//! The order the copies need is Metal's, each tried in a GPU case
//! (`metal4/tests/depth_plane_cases`): in the list's encoder blit work before the dispatch
//! and the dispatch before blit work; towards the queue, the copy in behind fragment work
//! (a pass that drew into the depth texture) and fragment work after the list behind the
//! copy back (a pass that tests against it).
use crate::resources::texture::{Format, SampleMode, TextureFacts, TextureKind};
use crate::resources::written_view::{Plane, WrittenViewDescription, WrittenViewPlaces};
use crate::translation::target_formats::{pixel_format_of_a_colour_target, pixel_format_of_a_depth_target};
use graphics_layer_metal::list::{Barrier, BarrierScope, Command, TextureLevel};
use graphics_layer_metal::pixel_format::{ColourPixelFormat, DepthPixelFormat, TargetPixelFormat};
use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::stages::{Stages, Visibility};
use graphics_layer_metal::target_texture::{StorageMode, TargetTextureDescription, TargetTextureMaking, TextureUsage};
use graphics_layer_metal::texture_view::ViewTextureType;

/// The part of a depth texture a written view is on, and the format of numbers the game
/// gives the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlaneWritten {
    pub plane: Plane,
    pub numbers: Format,
    pub mip: u32,
    pub first_layer: u32,
    pub layer_count: u32,
}

/// Why a written view on a plane of depth gets no texture of numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NotNumbers {
    /// The texture is not of rows and columns; by sga's number of its kind.
    KindOfTexture(u8),
    /// More than one sample a texel; by sga's number of the mode.
    Multisampled(u8),
    /// The mip or the layers lie outside the texture.
    PartsOutsideTheTexture,
    /// The format of numbers has no line among the colour formats, or Metal lets no program
    /// write it; by sga's number.
    Format(u8),
}

/// What a written view the game made with `description` on `texture` is on, where that is a
/// plane of a depth format; nothing where the view has the texture's format or the one given
/// (an ordinary written view).
///
/// TAKEN, NOT READ IN FULL: the layers. The game's maker reads them from the description for
/// a texture of several layers and for one more case, a mark of the texture this does not
/// read; for a texture of one layer the view is taken to be on that layer.
pub fn plane_written(places: &WrittenViewPlaces, description: &WrittenViewDescription, texture: &TextureFacts) -> Option<PlaneWritten> {
    let format = description.format.unwrap_or(texture.format);
    let (plane, numbers) = places.numbers_of_a_depth_plane(format, description.plane)?;
    let (first_layer, layer_count) = match texture.layer_count {
        0 | 1 => (0, 1),
        _ => (description.first_layer, description.layer_count),
    };
    Some(PlaneWritten {
        plane,
        numbers,
        mip: description.mip,
        first_layer,
        layer_count,
    })
}

/// The texture of numbers for `written` on `texture`: the size of the mip, its layers, one
/// level, read and written by programs, in memory of the GPU alone.
pub fn texture_of_numbers(written: &PlaneWritten, texture: &TextureFacts) -> Result<TargetTextureDescription, NotNumbers> {
    if texture.kind != TextureKind::Flat {
        return Err(NotNumbers::KindOfTexture(texture.kind_number));
    }
    let SampleMode(sample_mode) = texture.sample_mode;
    if sample_mode != 0 {
        return Err(NotNumbers::Multisampled(sample_mode));
    }
    let layers_end = written.first_layer.checked_add(written.layer_count);
    if written.mip >= texture.mip_count || written.layer_count == 0 || layers_end.is_none_or(|end| end > texture.layer_count.max(1)) {
        return Err(NotNumbers::PartsOutsideTheTexture);
    }
    let of_the_games_view = pixel_format_of_a_colour_target(written.numbers)
        .ok()
        .filter(|format| format.programs_may_write())
        .ok_or(NotNumbers::Format(written.numbers.0))?;
    let kept_as_floats = matches!(
        pixel_format_of_a_depth_target(texture.format),
        Ok(DepthPixelFormat::Depth32Float | DepthPixelFormat::Depth32FloatStencil8)
    );
    let pixel_format = match written.plane {
        Plane::Depth if kept_as_floats => ColourPixelFormat::R32Float,
        Plane::Depth | Plane::Stencil => of_the_games_view,
    };
    Ok(TargetTextureDescription {
        pixel_format: TargetPixelFormat::Colour(pixel_format),
        // As the game's maker chooses the view's kind: by the layers of the texture.
        texture_type: match texture.layer_count {
            0 | 1 => ViewTextureType::Flat,
            _ => ViewTextureType::FlatArray,
        },
        width: (texture.width >> written.mip).max(1),
        height: (texture.height >> written.mip).max(1),
        depth: 1,
        layer_count: written.layer_count,
        mip_count: 1,
        sample_count: 1,
        making: TargetTextureMaking {
            usage: TextureUsage::SHADER_READ.with(TextureUsage::SHADER_WRITE),
            storage_mode: StorageMode::Private,
        },
    })
}

/// The two textures of one written plane for the length of a dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaneAndNumbers {
    pub written: PlaneWritten,
    /// The texture of the layer's that holds the plane.
    pub plane_texture: TextureHandle,
    pub numbers: TextureHandle,
    /// The size of the texture of numbers.
    pub size: [u32; 2],
    /// Nothing but dispatches through these numbers has written the plane since they last held it.
    pub numbers_hold_the_plane: bool,
    /// Nothing reads the plane: the numbers stay where they are, and the plane is behind them.
    pub nobody_reads_the_plane: bool,
}

impl PlaneAndNumbers {
    fn layers(&self) -> impl Iterator<Item = (TextureLevel, TextureLevel)> + '_ {
        (0..self.written.layer_count).map(|layer| {
            (
                TextureLevel {
                    texture: self.plane_texture,
                    slice: self.written.first_layer + layer,
                    mip_level: self.written.mip,
                },
                TextureLevel {
                    texture: self.numbers,
                    slice: layer,
                    mip_level: 0,
                },
            )
        })
    }

    fn copy(&self, source: TextureLevel, target: TextureLevel) -> Command {
        Command::CopyTextureBoxAsBytes {
            source,
            source_origin: [0; 3],
            size: [self.size[0], self.size[1], 1],
            target,
            target_origin: [0; 3],
        }
    }
}

fn barrier(scope: BarrierScope, after_stages: Stages, before_stages: Stages) -> Command {
    Command::Barrier(Barrier {
        scope,
        after_stages,
        before_stages,
        visibility: Visibility::Device,
    })
}

/// What a list records in front of the dispatches that name `planes` in their tables: every
/// plane into its numbers, behind the fragment work of the queue, and the dispatches behind
/// that. Nothing for no plane.
pub fn copies_in(planes: &[PlaneAndNumbers]) -> Vec<Command> {
    if planes.iter().all(|plane| plane.numbers_hold_the_plane) {
        return Vec::new();
    }
    let mut commands = vec![barrier(BarrierScope::QueueToEncoder, Stages::FRAGMENT, Stages::BLIT)];
    for plane in planes.iter().filter(|plane| !plane.numbers_hold_the_plane) {
        commands.extend(
            plane
                .layers()
                .map(|(of_the_plane, of_the_numbers)| plane.copy(of_the_plane, of_the_numbers)),
        );
    }
    commands.push(barrier(BarrierScope::EncoderToEncoder, Stages::BLIT, Stages::DISPATCH));
    commands
}

/// What the list records behind those dispatches: the numbers back into every plane, behind
/// the dispatches, and the fragment work of the queue after the list behind that.
pub fn copies_back(planes: &[PlaneAndNumbers]) -> Vec<Command> {
    if planes.iter().all(|plane| plane.nobody_reads_the_plane) {
        return Vec::new();
    }
    let mut commands = vec![barrier(BarrierScope::EncoderToEncoder, Stages::DISPATCH, Stages::BLIT)];
    for plane in planes.iter().filter(|plane| !plane.nobody_reads_the_plane) {
        commands.extend(
            plane
                .layers()
                .map(|(of_the_plane, of_the_numbers)| plane.copy(of_the_numbers, of_the_plane)),
        );
    }
    commands.push(barrier(BarrierScope::EncoderToQueue, Stages::BLIT, Stages::FRAGMENT));
    commands
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::written_view::tests::fields;
    use graphics_layer_metal::pixel_format::ColourPixelFormat;

    fn depth_texture(format: u8, layer_count: u32) -> TextureFacts {
        TextureFacts {
            kind: TextureKind::Flat,
            kind_number: 2,
            format: Format(format),
            width: 1344,
            height: 840,
            depth: 1,
            layer_count,
            mip_count: 3,
            sample_mode: SampleMode(0),
            has_stencil_plane: format == 71 || format == 81,
        }
    }

    fn described(plane: u8, mip: u32, layers: (u32, u32)) -> WrittenViewDescription {
        WrittenViewDescription {
            format: None,
            plane,
            mip,
            first_layer: layers.0,
            layer_count: layers.1,
        }
    }

    #[test]
    fn a_view_on_a_plane_of_depth_is_numbers_and_any_other_view_is_not() {
        let places = WrittenViewPlaces::from_fields(fields).unwrap();
        let of_16_bits_with_stencil = depth_texture(71, 1);
        let depth = plane_written(&places, &described(1, 1, (7, 9)), &of_16_bits_with_stencil).unwrap();
        assert_eq!(
            (depth.plane, depth.numbers, depth.mip, depth.first_layer, depth.layer_count),
            (Plane::Depth, Format(72), 1, 0, 1)
        );
        let stencil = plane_written(&places, &described(2, 0, (0, 0)), &of_16_bits_with_stencil).unwrap();
        assert_eq!((stencil.plane, stencil.numbers), (Plane::Stencil, Format(90)));
        let layers = plane_written(&places, &described(1, 0, (2, 3)), &depth_texture(80, 6)).unwrap();
        assert_eq!((layers.numbers, layers.first_layer, layers.layer_count), (Format(82), 2, 3));
        assert_eq!(plane_written(&places, &described(1, 0, (0, 1)), &depth_texture(10, 1)), None);
        assert_eq!(plane_written(&places, &described(2, 0, (0, 1)), &depth_texture(70, 1)), None);
    }

    fn written(numbers: u8, mip: u32, layers: (u32, u32)) -> PlaneWritten {
        PlaneWritten {
            plane: Plane::Depth,
            numbers: Format(numbers),
            mip,
            first_layer: layers.0,
            layer_count: layers.1,
        }
    }

    #[test]
    fn the_texture_of_numbers_has_the_size_of_the_mip_and_the_layers_of_the_view() {
        let numbers = texture_of_numbers(&written(56, 1, (2, 3)), &depth_texture(55, 6)).unwrap();
        assert_eq!(numbers.pixel_format, TargetPixelFormat::Colour(ColourPixelFormat::R16Unorm));
        assert_eq!(
            (numbers.width, numbers.height, numbers.layer_count, numbers.mip_count),
            (672, 420, 3, 1)
        );
        assert_eq!(numbers.texture_type, ViewTextureType::FlatArray);
        assert_eq!(numbers.making.usage, TextureUsage::SHADER_READ.with(TextureUsage::SHADER_WRITE));
        let flat = texture_of_numbers(&written(41, 0, (0, 1)), &depth_texture(40, 1)).unwrap();
        assert_eq!(flat.texture_type, ViewTextureType::Flat);
        assert_eq!(flat.pixel_format, TargetPixelFormat::Colour(ColourPixelFormat::R32Float));
    }

    #[test]
    fn the_numbers_of_a_depth_plane_kept_as_floats_are_floats_whatever_the_game_gives_the_view() {
        // 16 bits with stencil: the game gives the view numbers of 16 bits (56) and of a byte (62).
        let with_stencil = depth_texture(118, 1);
        let depth = texture_of_numbers(&written(56, 0, (0, 1)), &with_stencil).unwrap();
        assert_eq!(depth.pixel_format, TargetPixelFormat::Colour(ColourPixelFormat::R32Float));
        let stencil = PlaneWritten {
            plane: Plane::Stencil,
            ..written(62, 0, (0, 1))
        };
        let stencil = texture_of_numbers(&stencil, &with_stencil).unwrap();
        assert_eq!(stencil.pixel_format, TargetPixelFormat::Colour(ColourPixelFormat::R8Uint));
        // Plain 16 bits stay 16 bits.
        let plain = texture_of_numbers(&written(56, 0, (0, 1)), &depth_texture(55, 1)).unwrap();
        assert_eq!(plain.pixel_format, TargetPixelFormat::Colour(ColourPixelFormat::R16Unorm));
    }

    #[test]
    fn what_has_no_texture_of_numbers_is_said() {
        let texture = depth_texture(55, 6);
        let refused = |written: PlaneWritten, texture: &TextureFacts| texture_of_numbers(&written, texture).unwrap_err();
        assert_eq!(refused(written(56, 3, (0, 1)), &texture), NotNumbers::PartsOutsideTheTexture);
        assert_eq!(refused(written(56, 0, (4, 3)), &texture), NotNumbers::PartsOutsideTheTexture);
        assert_eq!(refused(written(56, 0, (0, 0)), &texture), NotNumbers::PartsOutsideTheTexture);
        assert_eq!(refused(written(200, 0, (0, 1)), &texture), NotNumbers::Format(200));
        let multisampled = TextureFacts {
            sample_mode: SampleMode(2),
            ..texture
        };
        assert_eq!(refused(written(56, 0, (0, 1)), &multisampled), NotNumbers::Multisampled(2));
        let volume = TextureFacts {
            kind: TextureKind::Volume,
            kind_number: 5,
            ..texture
        };
        assert_eq!(refused(written(56, 0, (0, 1)), &volume), NotNumbers::KindOfTexture(5));
    }

    #[test]
    fn the_copies_stand_around_the_dispatches_in_metals_order() {
        let plane = PlaneAndNumbers {
            written: written(56, 1, (2, 2)),
            plane_texture: TextureHandle(7),
            numbers: TextureHandle(9),
            size: [672, 420],
            numbers_hold_the_plane: false,
            nobody_reads_the_plane: false,
        };
        let level = |texture, slice, mip_level| TextureLevel {
            texture: TextureHandle(texture),
            slice,
            mip_level,
        };
        let copy = |source, target| Command::CopyTextureBoxAsBytes {
            source,
            source_origin: [0; 3],
            size: [672, 420, 1],
            target,
            target_origin: [0; 3],
        };
        assert_eq!(
            copies_in(&[plane]),
            vec![
                barrier(BarrierScope::QueueToEncoder, Stages::FRAGMENT, Stages::BLIT),
                copy(level(7, 2, 1), level(9, 0, 0)),
                copy(level(7, 3, 1), level(9, 1, 0)),
                barrier(BarrierScope::EncoderToEncoder, Stages::BLIT, Stages::DISPATCH),
            ]
        );
        assert_eq!(
            copies_back(&[plane]),
            vec![
                barrier(BarrierScope::EncoderToEncoder, Stages::DISPATCH, Stages::BLIT),
                copy(level(9, 0, 0), level(7, 2, 1)),
                copy(level(9, 1, 0), level(7, 3, 1)),
                barrier(BarrierScope::EncoderToQueue, Stages::BLIT, Stages::FRAGMENT),
            ]
        );
        assert!(copies_in(&[]).is_empty() && copies_back(&[]).is_empty());
        let held = PlaneAndNumbers {
            numbers_hold_the_plane: true,
            ..plane
        };
        assert!(copies_in(&[held]).is_empty());
        assert_eq!(copies_back(&[held]), copies_back(&[plane]));
        assert_eq!(copies_in(&[held, plane]), copies_in(&[plane]));
        let unread = PlaneAndNumbers {
            nobody_reads_the_plane: true,
            ..held
        };
        assert!(copies_back(&[unread]).is_empty());
        assert_eq!(copies_back(&[unread, plane]), copies_back(&[plane]));
    }
}
