//! A copy of the layer between two textures: the list the layer makes of it
//! (`crate::live::copy_pass` asks for it), between the textures of the layer that stand for the
//! game's two (`crate::live::textures_of_the_game`).
use super::compute_run::ComputeRun;
use crate::resources::copy::TextureSide;
use crate::resources::texture::TextureFacts;
use crate::resources::texture_copy::{CopiedTexture, CopyNotTranslated, copy_between_textures};
use graphics_layer_metal::list::RecordedList;
use graphics_layer_metal::render_pass::TextureHandle;

/// A resource of the game by the object the device made for it: the word the game's
/// resource holds for that object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ObjectOfTheDevice(pub usize);

/// No texture of the layer's stands for a side of a copy: nobody made one, or its owner
/// names none for a copy (`crate::live::textures_of_the_game` counts which).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoTextureForACopy;

/// The texture of the layer's that stands for an object of the game's.
pub type TextureOfAnObject = fn(ObjectOfTheDevice) -> Result<TextureHandle, NoTextureForACopy>;

/// One side of a copy between textures, read from the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SideOfACopy {
    pub side: TextureSide,
    pub of_the_device: ObjectOfTheDevice,
    pub facts: TextureFacts,
    /// Its memory is plain memory for the CPU: no texture of the layer's stands for it.
    pub is_plain_memory: bool,
}

/// Why the layer has no list for a copy the game asks between two textures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoListOfACopy {
    NoTextureForTheSource,
    NoTextureForTheTarget,
    /// A side has a stencil plane beside its depth: the game copies a part of one plane, and
    /// Metal copies the two planes of such a texture together.
    ASideHasTwoPlanes,
    NotTranslated(CopyNotTranslated),
}

/// The layer's list of the copy from `source` to `target`, between the textures `texture_of`
/// gives for the two objects.
pub fn list_of_a_copy(texture_of: TextureOfAnObject, source: &SideOfACopy, target: &SideOfACopy) -> Result<RecordedList, NoListOfACopy> {
    if source.facts.has_stencil_plane || target.facts.has_stencil_plane {
        return Err(NoListOfACopy::ASideHasTwoPlanes);
    }
    let copied = |side: &SideOfACopy| texture_of(side.of_the_device).map(|handle| CopiedTexture { handle, facts: side.facts });
    let (source_texture, target_texture) = match (copied(source), copied(target)) {
        (Ok(source_texture), Ok(target_texture)) => (source_texture, target_texture),
        (Err(NoTextureForACopy), _) => return Err(NoListOfACopy::NoTextureForTheSource),
        (_, Err(NoTextureForACopy)) => return Err(NoListOfACopy::NoTextureForTheTarget),
    };
    let copies =
        copy_between_textures((&source.side, &source_texture), (&target.side, &target_texture)).map_err(NoListOfACopy::NotTranslated)?;
    let mut run = ComputeRun::new();
    for copy in copies {
        run.copy(copy);
    }
    Ok(run.finish().list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::bound::ResourceObject;
    use crate::resources::copy::{CopiedPart, TexelBox};
    use crate::resources::texture::{Format, SampleMode, TextureKind};

    fn side(object: usize, has_stencil_plane: bool) -> SideOfACopy {
        SideOfACopy {
            side: TextureSide {
                texture: ResourceObject(object),
                part: CopiedPart::Numbered(0),
                texels: TexelBox {
                    left: 0,
                    top: 0,
                    front: 0,
                    right: 0,
                    bottom: 0,
                    back: 0,
                },
            },
            of_the_device: ObjectOfTheDevice(object),
            facts: TextureFacts {
                kind: TextureKind::Flat,
                kind_number: 0,
                format: Format(28),
                width: 64,
                height: 64,
                depth: 1,
                layer_count: 1,
                mip_count: 1,
                sample_mode: SampleMode(0),
                has_stencil_plane,
            },
            is_plain_memory: false,
        }
    }

    /// The rule: the layer has a texture for a depth texture too, so the copy itself refuses
    /// the one it cannot make, a side with two planes, before any texture is asked for.
    #[test]
    fn a_copy_with_a_side_of_two_planes_is_refused_by_name_whichever_side_it_is() {
        fn never_asked(_: ObjectOfTheDevice) -> Result<TextureHandle, NoTextureForACopy> {
            panic!("no texture is asked for a copy that is refused")
        }
        let (one_plane, two_planes) = (side(0x10, false), side(0x20, true));
        for (source, target) in [(&two_planes, &one_plane), (&one_plane, &two_planes)] {
            assert_eq!(
                list_of_a_copy(never_asked, source, target).unwrap_err(),
                NoListOfACopy::ASideHasTwoPlanes
            );
        }
    }
}
