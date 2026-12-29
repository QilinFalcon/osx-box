//! A copy the game asks between two textures of which one is plain memory for the CPU
//! (`super::texture_memory`), as the commands of a list that make it.
//!
//! Such a texture is no texture of the GPU: its texels lie row after row in bytes of the
//! game's memory. The game's function asks one copy for each part, between a part of the
//! texture of the GPU and rows of those bytes. Which parts, which box and which corner is read
//! here from the game's two sides, as for a copy between two textures of the GPU.
//!
//! Where the rows of a part lie in the bytes (their first byte, the bytes of a row) is NOT
//! found here. It is taken from what the game's own function asks (`RowsOfTheGame`): the game
//! gets it from the platform's description of the texture, which the layer does not make. Here
//! it is only held against what the layer knows: a row is whole texels and not shorter than
//! the part is wide, and the bytes of the box lie inside the memory. This ends when the layer
//! answers the game's copy function whole and lays out the texture's bytes itself.
//!
//! Images of a part with depth are taken to follow each other without a gap: an image is the
//! rows of the part's height.
use super::copy::{CopiedPart, TexelBox, TextureSide};
use super::parts::Part;
use super::texture::TextureFacts;
use super::texture_copy::{CopiedTexture, CopyNotTranslated, box_of_the_source, whole_level};
use graphics_layer_metal::list::{BoxBytes, BufferBytes, Command, TextureLevel};

/// Which side of the copy is the texture in plain memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowsAre {
    TheSource = 0,
    TheTarget = 1,
}

/// One copy the game's function is to ask for a call, as the layer reads the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartWithRows {
    /// Of the texture of the GPU, numbered mips first, then layers.
    pub part_of_the_texture: u32,
    /// Of the texture in plain memory.
    pub part_of_the_rows: u32,
    /// Left, top and front in the target.
    pub corner: [u32; 3],
    /// Nothing for the whole part of the source.
    pub source_box: Option<TexelBox>,
}

/// The copies of one call in the order of their parts. `source` and `target` are the two sides
/// with what their textures say of themselves.
pub fn parts_with_rows(
    source: (&TextureSide, &TextureFacts),
    target: (&TextureSide, &TextureFacts),
    rows_are: RowsAre,
) -> Result<Vec<PartWithRows>, CopyNotTranslated> {
    let ((source_side, of_the_source), (target_side, of_the_target)) = (source, target);
    let (CopiedPart::Numbered(source_part), CopiedPart::Numbered(target_part)) = (source_side.part, target_side.part) else {
        if (of_the_source.mip_count, of_the_source.layer_count) != (of_the_target.mip_count, of_the_target.layer_count) {
            return Err(CopyNotTranslated::TwoFormatsWithOtherParts);
        }
        return Ok((0..of_the_source.mip_count * of_the_source.layer_count)
            .map(|part| PartWithRows {
                part_of_the_texture: part,
                part_of_the_rows: part,
                corner: [0; 3],
                source_box: None,
            })
            .collect());
    };
    let (part_of_the_rows, part_of_the_texture) = match rows_are {
        RowsAre::TheSource => (source_part, target_part),
        RowsAre::TheTarget => (target_part, source_part),
    };
    Ok(vec![PartWithRows {
        part_of_the_texture,
        part_of_the_rows,
        corner: [target_side.texels.left, target_side.texels.top, 0],
        source_box: (!source_side.texels.is_one_point()).then_some(source_side.texels),
    }])
}

/// Where the game's function says the rows of one part lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowsOfTheGame {
    /// Bytes of the plain memory from its start to the first row of the part.
    pub first_byte: u64,
    pub row_byte_count: u32,
    /// How many bytes the plain memory has.
    pub memory_byte_count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowsDoNotFit {
    NotTranslated(CopyNotTranslated),
    ARowIsNotWholeTexels,
    ARowIsShorterThanThePart,
    TheBoxIsOutsideThePart,
    TheBytesAreOutsideTheMemory,
}

/// The command that makes one copy, with the place of its bytes left open
/// (`BufferBytes::LATE`), and the bytes it reads or writes in the plain memory: the first, from
/// the memory's start, and how many.
pub fn command_of_a_part(
    part: &PartWithRows,
    texture: &CopiedTexture,
    of_the_rows: &TextureFacts,
    rows: &RowsOfTheGame,
    rows_are: RowsAre,
    texel_byte_count: u32,
) -> Result<(Command, [u64; 2]), RowsDoNotFit> {
    let level_of = |number, facts: &TextureFacts| {
        Part::from_number(number, facts.mip_count, facts.layer_count)
            .ok_or(RowsDoNotFit::NotTranslated(CopyNotTranslated::NoSuchPart))
            .and_then(|part| match part.plane {
                0 => Ok(part),
                _ => Err(RowsDoNotFit::NotTranslated(CopyNotTranslated::StencilPlane)),
            })
    };
    let (in_the_texture, in_the_rows) = (
        level_of(part.part_of_the_texture, &texture.facts)?,
        level_of(part.part_of_the_rows, of_the_rows)?,
    );
    let (_, level_of_the_texture) = whole_level(&texture.facts, in_the_texture.mip);
    let (_, level_of_the_rows) = whole_level(of_the_rows, in_the_rows.mip);
    let (of_the_source, level_of_the_source) = match rows_are {
        RowsAre::TheSource => (of_the_rows, level_of_the_rows),
        RowsAre::TheTarget => (&texture.facts, level_of_the_texture),
    };
    let (source_origin, size) = match part.source_box {
        None => ([0; 3], level_of_the_source),
        Some(texels) => box_of_the_source(texels, of_the_source.kind).map_err(RowsDoNotFit::NotTranslated)?,
    };
    let (origin_in_the_rows, origin_in_the_texture) = match rows_are {
        RowsAre::TheSource => (source_origin, part.corner),
        RowsAre::TheTarget => (part.corner, source_origin),
    };
    let fits =
        |origin: [u32; 3], level: [u32; 3]| (0..3).all(|axis| origin[axis].checked_add(size[axis]).is_some_and(|far| far <= level[axis]));
    if !fits(origin_in_the_rows, level_of_the_rows) || !fits(origin_in_the_texture, level_of_the_texture) {
        return Err(RowsDoNotFit::TheBoxIsOutsideThePart);
    }
    let row = rows.row_byte_count;
    if texel_byte_count == 0 || !row.is_multiple_of(texel_byte_count) {
        return Err(RowsDoNotFit::ARowIsNotWholeTexels);
    }
    if u64::from(row) < u64::from(level_of_the_rows[0]) * u64::from(texel_byte_count) {
        return Err(RowsDoNotFit::ARowIsShorterThanThePart);
    }
    let outside = RowsDoNotFit::TheBytesAreOutsideTheMemory;
    let image = row.checked_mul(level_of_the_rows[1]).ok_or(outside)?;
    let (row, image, texel) = (u64::from(row), u64::from(image), u64::from(texel_byte_count));
    let [left, top, front] = origin_in_the_rows.map(u64::from);
    let [width, height, depth] = size.map(u64::from);
    let first_byte = rows
        .first_byte
        .checked_add(front * image + top * row + left * texel)
        .ok_or(outside)?;
    let byte_count = (depth - 1) * image + (height - 1) * row + width * texel;
    if first_byte.checked_add(byte_count).is_none_or(|end| end > rows.memory_byte_count) {
        return Err(outside);
    }
    let bytes = BoxBytes {
        bytes: BufferBytes::LATE,
        row_byte_count: rows.row_byte_count,
        image_byte_count: image as u32,
    };
    let level = TextureLevel {
        texture: texture.handle,
        slice: in_the_texture.layer,
        mip_level: in_the_texture.mip,
    };
    let command = match rows_are {
        RowsAre::TheSource => Command::CopyBufferToTexture {
            source: bytes,
            size,
            target: level,
            target_origin: origin_in_the_texture,
        },
        RowsAre::TheTarget => Command::CopyTextureToBuffer {
            source: level,
            source_origin: origin_in_the_texture,
            size,
            target: bytes,
        },
    };
    Ok((command, [first_byte, byte_count]))
}

#[cfg(test)]
mod tests {
    use super::super::texture::{Format, SampleMode, TextureKind};
    use super::*;
    use crate::pass::bound::ResourceObject;
    use graphics_layer_metal::render_pass::TextureHandle;

    const FACTS: TextureFacts = TextureFacts {
        kind: TextureKind::Flat,
        kind_number: 0,
        format: Format(28),
        width: 64,
        height: 32,
        depth: 1,
        layer_count: 2,
        mip_count: 3,
        sample_mode: SampleMode(0),
        has_stencil_plane: false,
    };
    const TEXTURE: CopiedTexture = CopiedTexture {
        handle: TextureHandle(0x51),
        facts: FACTS,
    };
    const A_BOX: TexelBox = TexelBox {
        left: 4,
        top: 2,
        front: 0,
        right: 12,
        bottom: 8,
        back: 1,
    };
    /// Mip 1 of layer 1: 32 by 16 texels of 4 bytes, in rows of 160 bytes.
    const ROWS: RowsOfTheGame = RowsOfTheGame {
        first_byte: 1000,
        row_byte_count: 160,
        memory_byte_count: 1000 + 15 * 160 + 128,
    };

    fn side(part: CopiedPart, texels: TexelBox) -> TextureSide {
        TextureSide {
            texture: ResourceObject(0x1000),
            part,
            texels,
        }
    }

    fn one_part(source_box: Option<TexelBox>, corner: [u32; 3]) -> PartWithRows {
        PartWithRows {
            part_of_the_texture: 4,
            part_of_the_rows: 4,
            corner,
            source_box,
        }
    }

    #[test]
    fn every_part_is_one_whole_copy_for_each_mip_of_each_layer() {
        let every = side(CopiedPart::Every, TexelBox::default());
        let parts = parts_with_rows((&every, &FACTS), (&every, &FACTS), RowsAre::TheSource).unwrap();
        assert_eq!(parts.len(), 6);
        assert_eq!(
            parts[5],
            PartWithRows {
                part_of_the_texture: 5,
                part_of_the_rows: 5,
                corner: [0; 3],
                source_box: None,
            }
        );
        let fewer_mips = TextureFacts { mip_count: 1, ..FACTS };
        assert_eq!(
            parts_with_rows((&every, &FACTS), (&every, &fewer_mips), RowsAre::TheSource),
            Err(CopyNotTranslated::TwoFormatsWithOtherParts)
        );
    }

    #[test]
    fn one_part_keeps_each_sides_number_the_box_and_the_targets_corner() {
        let source = side(CopiedPart::Numbered(1), A_BOX);
        let target = side(
            CopiedPart::Numbered(4),
            TexelBox {
                left: 16,
                top: 8,
                ..TexelBox::default()
            },
        );
        let expected = |part_of_the_rows, part_of_the_texture| {
            Ok(vec![PartWithRows {
                part_of_the_texture,
                part_of_the_rows,
                corner: [16, 8, 0],
                source_box: Some(A_BOX),
            }])
        };
        assert_eq!(
            parts_with_rows((&source, &FACTS), (&target, &FACTS), RowsAre::TheSource),
            expected(1, 4)
        );
        assert_eq!(
            parts_with_rows((&source, &FACTS), (&target, &FACTS), RowsAre::TheTarget),
            expected(4, 1)
        );
        let whole = side(CopiedPart::Numbered(1), TexelBox::default());
        let parts = parts_with_rows((&whole, &FACTS), (&target, &FACTS), RowsAre::TheSource).unwrap();
        assert_eq!(parts[0].source_box, None);
    }

    #[test]
    fn a_whole_part_out_of_rows_reads_from_their_first_byte_to_the_last_texel() {
        let (command, bytes) = command_of_a_part(&one_part(None, [0; 3]), &TEXTURE, &FACTS, &ROWS, RowsAre::TheSource, 4).unwrap();
        assert_eq!(
            command,
            Command::CopyBufferToTexture {
                source: BoxBytes {
                    bytes: BufferBytes::LATE,
                    row_byte_count: 160,
                    image_byte_count: 160 * 16,
                },
                size: [32, 16, 1],
                target: TextureLevel {
                    texture: TextureHandle(0x51),
                    slice: 1,
                    mip_level: 1,
                },
                target_origin: [0; 3],
            }
        );
        assert_eq!(bytes, [1000, 15 * 160 + 128]);
    }

    #[test]
    fn a_box_starts_in_the_rows_where_its_corner_lies() {
        let (command, bytes) =
            command_of_a_part(&one_part(Some(A_BOX), [16, 8, 0]), &TEXTURE, &FACTS, &ROWS, RowsAre::TheSource, 4).unwrap();
        let Command::CopyBufferToTexture { size, target_origin, .. } = command else {
            panic!("{command:?}")
        };
        assert_eq!((size, target_origin), ([8, 6, 1], [16, 8, 0]));
        assert_eq!(bytes, [1000 + 2 * 160 + 4 * 4, 5 * 160 + 8 * 4]);

        let (command, bytes) =
            command_of_a_part(&one_part(Some(A_BOX), [16, 8, 0]), &TEXTURE, &FACTS, &ROWS, RowsAre::TheTarget, 4).unwrap();
        let Command::CopyTextureToBuffer { source_origin, size, .. } = command else {
            panic!("{command:?}")
        };
        assert_eq!((source_origin, size), ([4, 2, 0], [8, 6, 1]));
        assert_eq!(bytes, [1000 + 8 * 160 + 16 * 4, 5 * 160 + 8 * 4]);
    }

    #[test]
    fn rows_that_do_not_hold_the_part_are_refused_each_with_its_reason() {
        let refused = |part: PartWithRows, rows: RowsOfTheGame, texel_byte_count| {
            command_of_a_part(&part, &TEXTURE, &FACTS, &rows, RowsAre::TheSource, texel_byte_count).unwrap_err()
        };
        let whole = one_part(None, [0; 3]);
        assert_eq!(
            refused(
                whole,
                RowsOfTheGame {
                    row_byte_count: 124,
                    ..ROWS
                },
                4
            ),
            RowsDoNotFit::ARowIsShorterThanThePart
        );
        assert_eq!(
            refused(
                whole,
                RowsOfTheGame {
                    row_byte_count: 162,
                    ..ROWS
                },
                4
            ),
            RowsDoNotFit::ARowIsNotWholeTexels
        );
        assert_eq!(
            refused(
                whole,
                RowsOfTheGame {
                    memory_byte_count: ROWS.memory_byte_count - 1,
                    ..ROWS
                },
                4
            ),
            RowsDoNotFit::TheBytesAreOutsideTheMemory
        );
        assert_eq!(refused(one_part(None, [1, 0, 0]), ROWS, 4), RowsDoNotFit::TheBoxIsOutsideThePart);
        let wide = TexelBox { right: 33, ..A_BOX };
        assert_eq!(refused(one_part(Some(wide), [0; 3]), ROWS, 4), RowsDoNotFit::TheBoxIsOutsideThePart);
        let no_such_part = PartWithRows {
            part_of_the_rows: 12,
            ..whole
        };
        assert_eq!(
            refused(no_such_part, ROWS, 4),
            RowsDoNotFit::NotTranslated(CopyNotTranslated::NoSuchPart)
        );
    }
}
