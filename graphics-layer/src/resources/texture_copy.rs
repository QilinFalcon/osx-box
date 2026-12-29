//! A copy the game asks between two textures (`super::copy`), as the commands of a list that
//! make it: one, or one for each part where the two textures have two formats.
//!
//! sga names a side by a texture, a part of it (or every part) and a box of texels. Where a
//! copy lands in the target is the near corner of the target's box, left and top; the game
//! gives no depth there, and the copy starts at the target's front. A source box whose corners
//! are one point means the whole part.
//!
//! Between two formats Metal copies nothing from texture to texture. Such a copy is a box as
//! bytes for each part (`graphics_layer_metal::list::Command::CopyTextureBoxAsBytes`): the bytes of
//! the source's texels or blocks become the target's. Whether the two formats share their
//! bytes is known where the list is encoded, which knows Metal's formats and refuses the list;
//! nothing here knows what an sga format holds.
//!
//! Not translated here, each with its reason (`CopyNotTranslated`): a part in the stencil
//! plane; every part between two formats whose textures have other counts of parts. A texture
//! with a stencil plane beside its depth never comes here: a copy of one plane of two is not
//! translated, and `crate::pass::copy_host::list_of_a_copy` refuses it by name.
use super::copy::{CopiedPart, TexelBox, TextureSide};
use super::parts::Part;
use super::texture::{TextureFacts, TextureKind};
use graphics_layer_metal::list::{TextureCopy, TextureLevel};
use graphics_layer_metal::render_pass::TextureHandle;

/// One texture of a copy: what the host keeps for it and what it says of itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopiedTexture {
    pub handle: TextureHandle,
    pub facts: TextureFacts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyNotTranslated {
    /// Every part between two formats, and the two textures have other counts of mips or
    /// layers.
    TwoFormatsWithOtherParts = 0,
    /// A side names a part its texture does not have.
    NoSuchPart = 1,
    StencilPlane = 2,
    /// The source box is turned inside out, or holds no texel in a direction.
    BoxWithoutTexels = 3,
    /// A box with a front in a texture that has no depth.
    FrontInATextureWithoutDepth = 4,
    /// Every part of a texture onto itself.
    EveryPartOntoItself = 5,
}

impl CopyNotTranslated {
    pub const COUNT_NAMES: [&'static str; 6] = [
        "not translated: every part between two formats whose textures have other counts of parts",
        "not translated: a side names a part its texture does not have",
        "not translated: a part in the stencil plane",
        "not translated: the source box holds no texel",
        "not translated: a box with a front in a texture without depth",
        "not translated: every part of a texture onto itself",
    ];
}

fn level_of(side: &TextureSide, texture: &CopiedTexture) -> Result<TextureLevel, CopyNotTranslated> {
    let number = match side.part {
        // Only where both sides are one texture does "every part" stand beside a single part
        // (`AskedCopy::form`); the game's function then takes the first part.
        CopiedPart::Every => 0,
        CopiedPart::Numbered(number) => number,
    };
    let part = Part::from_number(number, texture.facts.mip_count, texture.facts.layer_count).ok_or(CopyNotTranslated::NoSuchPart)?;
    if part.plane != 0 {
        return Err(CopyNotTranslated::StencilPlane);
    }
    Ok(TextureLevel {
        texture: texture.handle,
        slice: part.layer,
        mip_level: part.mip,
    })
}

/// Origin and size of the source box in Metal's words.
pub(super) fn box_of_the_source(texels: TexelBox, kind: TextureKind) -> Result<([u32; 3], [u32; 3]), CopyNotTranslated> {
    let length = |near: u32, far: u32| {
        far.checked_sub(near)
            .filter(|length| *length != 0)
            .ok_or(CopyNotTranslated::BoxWithoutTexels)
    };
    let (width, height) = (length(texels.left, texels.right)?, length(texels.top, texels.bottom)?);
    let (front, depth) = match kind {
        TextureKind::Volume => (texels.front, length(texels.front, texels.back)?),
        TextureKind::SingleRow | TextureKind::Flat if texels.front != 0 => return Err(CopyNotTranslated::FrontInATextureWithoutDepth),
        TextureKind::SingleRow | TextureKind::Flat => (0, 1),
    };
    Ok(([texels.left, texels.top, front], [width, height, depth]))
}

/// The whole of one mip level as a box: its origin and its size.
pub(super) fn whole_level(facts: &TextureFacts, mip: u32) -> ([u32; 3], [u32; 3]) {
    let length = |of_the_texture: u32| (of_the_texture >> mip).max(1);
    let depth = match facts.kind {
        TextureKind::Volume => length(facts.depth),
        TextureKind::SingleRow | TextureKind::Flat => 1,
    };
    ([0; 3], [length(facts.width), length(facts.height), depth])
}

/// The copies of a list for a copy between two formats: a box as bytes for each part.
fn boxes_as_bytes(
    source: (&TextureSide, &CopiedTexture),
    target: (&TextureSide, &CopiedTexture),
) -> Result<Vec<TextureCopy>, CopyNotTranslated> {
    let ((source_side, source_texture), (target_side, target_texture)) = (source, target);
    let (of_the_source, of_the_target) = (&source_texture.facts, &target_texture.facts);
    if source_side.part == CopiedPart::Every || target_side.part == CopiedPart::Every {
        if (of_the_source.mip_count, of_the_source.layer_count) != (of_the_target.mip_count, of_the_target.layer_count) {
            return Err(CopyNotTranslated::TwoFormatsWithOtherParts);
        }
        let parts = (0..of_the_source.layer_count).flat_map(|layer| (0..of_the_source.mip_count).map(move |mip| (layer, mip)));
        return Ok(parts
            .map(|(slice, mip_level)| {
                let (source_origin, size) = whole_level(of_the_source, mip_level);
                let level = |texture: &CopiedTexture| TextureLevel {
                    texture: texture.handle,
                    slice,
                    mip_level,
                };
                TextureCopy::BoxAsBytes {
                    source: level(source_texture),
                    source_origin,
                    size,
                    target: level(target_texture),
                    target_origin: [0; 3],
                }
            })
            .collect());
    }
    let (source_level, target_level) = (level_of(source_side, source_texture)?, level_of(target_side, target_texture)?);
    let (source_origin, size, target_origin) = if source_side.texels.is_one_point() {
        let (origin, size) = whole_level(of_the_source, source_level.mip_level);
        (origin, size, [0; 3])
    } else {
        let (origin, size) = box_of_the_source(source_side.texels, of_the_source.kind)?;
        (origin, size, [target_side.texels.left, target_side.texels.top, 0])
    };
    Ok(vec![TextureCopy::BoxAsBytes {
        source: source_level,
        source_origin,
        size,
        target: target_level,
        target_origin,
    }])
}

/// The copies of a list for a copy from `source` to `target`. Whether the textures fit them
/// (sizes, the box inside both levels, corners of blocks, formats that share their bytes) is
/// checked where the list is encoded, which refuses the list.
pub fn copy_between_textures(
    source: (&TextureSide, &CopiedTexture),
    target: (&TextureSide, &CopiedTexture),
) -> Result<Vec<TextureCopy>, CopyNotTranslated> {
    if source.1.facts.format != target.1.facts.format {
        return boxes_as_bytes(source, target);
    }
    copy_in_one_format(source, target).map(|copy| vec![copy])
}

fn copy_in_one_format(
    source: (&TextureSide, &CopiedTexture),
    target: (&TextureSide, &CopiedTexture),
) -> Result<TextureCopy, CopyNotTranslated> {
    let ((source_side, source_texture), (target_side, target_texture)) = (source, target);
    let names_every_part = source_side.part == CopiedPart::Every || target_side.part == CopiedPart::Every;
    if names_every_part && source_side.texture != target_side.texture {
        return Ok(TextureCopy::Whole {
            source: source_texture.handle,
            target: target_texture.handle,
        });
    }
    if source_side.part == CopiedPart::Every && target_side.part == CopiedPart::Every {
        return Err(CopyNotTranslated::EveryPartOntoItself);
    }
    let (source_level, target_level) = (level_of(source_side, source_texture)?, level_of(target_side, target_texture)?);
    if source_side.texels.is_one_point() {
        return Ok(TextureCopy::Level {
            source: source_level,
            target: target_level,
        });
    }
    let (source_origin, size) = box_of_the_source(source_side.texels, source_texture.facts.kind)?;
    Ok(TextureCopy::Box {
        source: source_level,
        source_origin,
        size,
        target: target_level,
        target_origin: [target_side.texels.left, target_side.texels.top, 0],
    })
}

#[cfg(test)]
mod tests {
    use super::super::texture::{Format, SampleMode};
    use super::*;
    use crate::pass::bound::ResourceObject;

    fn texture(handle: u64, format: u8, kind: TextureKind) -> CopiedTexture {
        CopiedTexture {
            handle: TextureHandle(handle),
            facts: TextureFacts {
                kind,
                kind_number: 0,
                format: Format(format),
                width: 64,
                height: 64,
                depth: 1,
                layer_count: 3,
                mip_count: 4,
                sample_mode: SampleMode(0),
                has_stencil_plane: false,
            },
        }
    }

    fn side(object: usize, part: CopiedPart, texels: TexelBox) -> TextureSide {
        TextureSide {
            texture: ResourceObject(object),
            part,
            texels,
        }
    }

    const WHOLE: TexelBox = TexelBox {
        left: 0,
        top: 0,
        front: 0,
        right: 0,
        bottom: 0,
        back: 0,
    };
    const A_BOX: TexelBox = TexelBox {
        left: 4,
        top: 8,
        front: 0,
        right: 20,
        bottom: 16,
        back: 1,
    };

    fn translated(source: TextureSide, target: TextureSide, kind: TextureKind) -> Result<TextureCopy, CopyNotTranslated> {
        copy_between_textures((&source, &texture(0x51, 2, kind)), (&target, &texture(0x52, 2, kind))).map(|copies| {
            let [copy] = copies[..] else { panic!("{copies:?}") };
            copy
        })
    }

    #[test]
    fn every_part_of_another_texture_is_one_copy_of_the_whole() {
        let copy = translated(
            side(1, CopiedPart::Every, WHOLE),
            side(2, CopiedPart::Numbered(0), WHOLE),
            TextureKind::Flat,
        );
        assert_eq!(
            copy,
            Ok(TextureCopy::Whole {
                source: TextureHandle(0x51),
                target: TextureHandle(0x52),
            })
        );
    }

    #[test]
    fn a_part_is_named_by_mip_then_layer() {
        // Four mips: part 6 is mip 2 of layer 1, part 9 mip 1 of layer 2.
        let copy = translated(
            side(1, CopiedPart::Numbered(6), WHOLE),
            side(2, CopiedPart::Numbered(9), WHOLE),
            TextureKind::Flat,
        );
        let level = |texture, slice, mip_level| TextureLevel {
            texture: TextureHandle(texture),
            slice,
            mip_level,
        };
        assert_eq!(
            copy,
            Ok(TextureCopy::Level {
                source: level(0x51, 1, 2),
                target: level(0x52, 2, 1),
            })
        );
    }

    #[test]
    fn a_box_lands_at_the_near_corner_of_the_targets_box_at_its_front() {
        let target_box = TexelBox {
            left: 32,
            top: 40,
            front: 7,
            ..WHOLE
        };
        let copy = translated(
            side(1, CopiedPart::Numbered(0), A_BOX),
            side(1, CopiedPart::Numbered(1), target_box),
            TextureKind::Flat,
        );
        let Ok(TextureCopy::Box {
            source_origin,
            size,
            target,
            target_origin,
            ..
        }) = copy
        else {
            panic!("{copy:?}");
        };
        assert_eq!((source_origin, size, target_origin), ([4, 8, 0], [16, 8, 1], [32, 40, 0]));
        assert_eq!((target.slice, target.mip_level), (0, 1));
    }

    #[test]
    fn a_box_of_a_volume_has_the_depth_asked() {
        let deep = TexelBox {
            front: 2,
            back: 5,
            ..A_BOX
        };
        let copy = translated(
            side(1, CopiedPart::Numbered(0), deep),
            side(2, CopiedPart::Numbered(0), WHOLE),
            TextureKind::Volume,
        );
        assert!(matches!(
            copy,
            Ok(TextureCopy::Box {
                source_origin: [4, 8, 2],
                size: [16, 8, 3],
                ..
            })
        ));
    }

    #[test]
    fn what_cannot_be_one_copy_between_textures_is_not_translated() {
        let one = |part| side(1, part, WHOLE);
        let flat = TextureKind::Flat;
        let not = |source, target| translated(source, target, flat).unwrap_err();
        // Three layers of four mips: twelve parts in a plane.
        assert_eq!(
            not(one(CopiedPart::Numbered(12)), one(CopiedPart::Numbered(0))),
            CopyNotTranslated::StencilPlane
        );
        assert_eq!(
            not(one(CopiedPart::Numbered(24)), one(CopiedPart::Numbered(0))),
            CopyNotTranslated::NoSuchPart
        );
        assert_eq!(
            not(one(CopiedPart::Every), one(CopiedPart::Every)),
            CopyNotTranslated::EveryPartOntoItself
        );
        let inside_out = TexelBox { right: 2, ..A_BOX };
        assert_eq!(
            not(side(1, CopiedPart::Numbered(0), inside_out), one(CopiedPart::Numbered(1))),
            CopyNotTranslated::BoxWithoutTexels
        );
        let with_a_front = TexelBox {
            front: 1,
            back: 2,
            ..A_BOX
        };
        assert_eq!(
            not(side(1, CopiedPart::Numbered(0), with_a_front), one(CopiedPart::Numbered(1))),
            CopyNotTranslated::FrontInATextureWithoutDepth
        );
    }

    #[test]
    fn between_two_formats_every_part_is_a_box_as_bytes() {
        let flat = TextureKind::Flat;
        let (of_one_format, of_another) = (texture(0x51, 2, flat), texture(0x52, 3, flat));
        let level = |texture, slice, mip_level| TextureLevel {
            texture: TextureHandle(texture),
            slice,
            mip_level,
        };
        // One part, whole: mip 2 of layer 1 of a texture of 64 texels a side.
        let (source, target) = (side(1, CopiedPart::Numbered(6), WHOLE), side(2, CopiedPart::Numbered(9), WHOLE));
        assert_eq!(
            copy_between_textures((&source, &of_one_format), (&target, &of_another)),
            Ok(vec![TextureCopy::BoxAsBytes {
                source: level(0x51, 1, 2),
                source_origin: [0; 3],
                size: [16, 16, 1],
                target: level(0x52, 2, 1),
                target_origin: [0; 3],
            }])
        );
        // A box of a part.
        let landing = TexelBox {
            left: 32,
            top: 40,
            ..WHOLE
        };
        let (source, target) = (side(1, CopiedPart::Numbered(0), A_BOX), side(2, CopiedPart::Numbered(0), landing));
        assert_eq!(
            copy_between_textures((&source, &of_one_format), (&target, &of_another)),
            Ok(vec![TextureCopy::BoxAsBytes {
                source: level(0x51, 0, 0),
                source_origin: [4, 8, 0],
                size: [16, 8, 1],
                target: level(0x52, 0, 0),
                target_origin: [32, 40, 0],
            }])
        );
        // Every part: three layers of four mips, layer by layer, each level whole.
        let (source, target) = (side(1, CopiedPart::Every, WHOLE), side(2, CopiedPart::Every, WHOLE));
        let copies = copy_between_textures((&source, &of_one_format), (&target, &of_another)).unwrap();
        assert_eq!(copies.len(), 12);
        assert_eq!(
            copies[5],
            TextureCopy::BoxAsBytes {
                source: level(0x51, 1, 1),
                source_origin: [0; 3],
                size: [32, 32, 1],
                target: level(0x52, 1, 1),
                target_origin: [0; 3],
            }
        );
        let mut with_fewer_mips = of_another;
        with_fewer_mips.facts.mip_count = 1;
        assert_eq!(
            copy_between_textures((&source, &of_one_format), (&target, &with_fewer_mips)),
            Err(CopyNotTranslated::TwoFormatsWithOtherParts)
        );
    }
}
