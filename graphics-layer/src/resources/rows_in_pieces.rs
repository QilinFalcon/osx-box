//! Rows of a level that lie one behind the other in the game's memory, as boxes a list can copy
//! out of the buffers they stand in. Pages that follow each other for the game need not do so in
//! a buffer, so a level can break anywhere between two elements, in the middle of a row too: up
//! to there it is the rest of a row, whole rows, and the beginning of one.
use crate::memory::pieces::Piece;
use graphics_layer_metal::list::{BoxBytes, BufferBytes};
use graphics_layer_metal::streamed_textures_of_the_layer::{BoxOfALevel, RowsOfALevel};

/// The boxes that make up the flat level `rows`, whose first element lies at `address`; `parts`
/// hold all its bytes, in the order of their addresses, and may hold more. Nothing where a part
/// ends inside an element.
pub fn boxes_of_a_level(rows: &RowsOfALevel, texels_along_an_element: u32, address: u64, parts: &[Piece]) -> Option<Vec<BoxOfALevel>> {
    let elements_in_a_row = rows.size[0].div_ceil(texels_along_an_element);
    let element_byte_count = u64::from(rows.row_byte_count / elements_in_a_row);
    let end = address + rows.byte_count() as u64;
    let mut boxes = Vec::new();
    for part in parts {
        let from = part.bytes.address.max(address);
        let to = (part.bytes.address + part.bytes.byte_count).min(end);
        if from >= to {
            continue;
        }
        if (from - address) % element_byte_count != 0 || (to - address) % element_byte_count != 0 {
            return None;
        }
        let mut element = ((from - address) / element_byte_count) as u32;
        let last = ((to - address) / element_byte_count) as u32;
        while element < last {
            let (column, row) = (element % elements_in_a_row, element / elements_in_a_row);
            let left = last - element;
            let (across, down) = match column == 0 && left >= elements_in_a_row {
                true => (elements_in_a_row, left / elements_in_a_row),
                false => (left.min(elements_in_a_row - column), 1),
            };
            let origin = [column * texels_along_an_element, row * texels_along_an_element, 0];
            let row_byte_count = across * element_byte_count as u32;
            boxes.push(BoxOfALevel {
                level: rows.level,
                layer: rows.layer,
                origin,
                size: [
                    (across * texels_along_an_element).min(rows.size[0] - origin[0]),
                    (down * texels_along_an_element).min(rows.size[1] - origin[1]),
                    1,
                ],
                rows: BoxBytes {
                    bytes: BufferBytes {
                        buffer: part.buffer,
                        first_byte: part.offset + (address + u64::from(element) * element_byte_count - part.bytes.address),
                    },
                    row_byte_count,
                    image_byte_count: row_byte_count * down,
                },
            });
            element += across * down;
        }
    }
    Some(boxes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::host::BytesOfTheGame;
    use graphics_layer_metal::list::BufferHandle;

    const ADDRESS: u64 = 0x1000;

    /// Puts the boxes together again out of buffers in which the parts lie far from each other
    /// and in turned order, and holds the level against the bytes of the game.
    fn comes_back(size: [u32; 2], texels_along_an_element: u32, element_byte_count: u32, breaks: &[u64]) -> usize {
        let across = size[0].div_ceil(texels_along_an_element);
        let down = size[1].div_ceil(texels_along_an_element);
        let rows = RowsOfALevel {
            level: 2,
            layer: 1,
            size,
            row_byte_count: across * element_byte_count,
            row_count: down,
            slice_count: 1,
        };
        // The parts begin before the level and end behind it.
        let game: Vec<u8> = (0..rows.byte_count() + 0x200).map(|place| (place * 31 + place / 253) as u8).collect();
        let first = ADDRESS - 0x100;
        let ends = breaks.iter().map(|at| ADDRESS + at).chain([first + game.len() as u64]);
        let mut buffer = vec![0u8; 3 * game.len()];
        let mut parts = Vec::new();
        let mut begins = first;
        let mut free = buffer.len() as u64;
        for end in ends {
            let byte_count = end - begins;
            free -= byte_count + 0x10;
            let there = (begins - first) as usize..(end - first) as usize;
            buffer[free as usize..(free + byte_count) as usize].copy_from_slice(&game[there]);
            parts.push(Piece {
                bytes: BytesOfTheGame { address: begins, byte_count },
                buffer: BufferHandle(5),
                offset: free,
            });
            begins = end;
        }
        let boxes = boxes_of_a_level(&rows, texels_along_an_element, ADDRESS, &parts).expect("breaks between elements");
        let mut texture = vec![None; rows.byte_count()];
        for of in &boxes {
            assert_eq!((of.level, of.layer, of.rows.bytes.buffer), (2, 1, BufferHandle(5)));
            for (texels, whole) in [(0, size[0]), (1, size[1])] {
                let ends = of.origin[texels] + of.size[texels];
                assert!(ends == whole || ends % texels_along_an_element == 0, "a box ends inside an element");
            }
            let of_a_row = (of.size[0].div_ceil(texels_along_an_element) * element_byte_count) as usize;
            assert_eq!(of_a_row, of.rows.row_byte_count as usize);
            for row in 0..of.size[1].div_ceil(texels_along_an_element) as usize {
                let into = (of.origin[1] / texels_along_an_element) as usize * rows.row_byte_count as usize
                    + row * rows.row_byte_count as usize
                    + (of.origin[0] / texels_along_an_element * element_byte_count) as usize;
                let from = of.rows.bytes.first_byte as usize + row * of_a_row;
                for byte in 0..of_a_row {
                    assert_eq!(texture[into + byte].replace(buffer[from + byte]), None, "copied twice");
                }
            }
        }
        let texture: Vec<u8> = texture.into_iter().map(|byte| byte.expect("every byte is copied")).collect();
        assert_eq!(texture, game[0x100..0x100 + rows.byte_count()]);
        boxes.len()
    }

    #[test]
    fn a_level_in_one_part_is_one_box() {
        assert_eq!(comes_back([64, 64], 4, 16, &[]), 1);
        assert_eq!(comes_back([1, 1], 4, 8, &[]), 1);
        assert_eq!(comes_back([30, 18], 4, 8, &[]), 1);
    }

    #[test]
    fn a_level_broken_between_rows_is_a_box_for_each_part() {
        assert_eq!(comes_back([64, 64], 4, 16, &[4 * 256, 8 * 256]), 3);
    }

    #[test]
    fn a_level_broken_inside_a_row_has_the_rest_of_it_whole_rows_and_the_beginning_of_one() {
        assert_eq!(comes_back([64, 64], 4, 16, &[3 * 16, 5 * 256 + 32]), 6);
        assert_eq!(comes_back([64, 64], 4, 16, &[16, 32]), 4);
        assert_eq!(comes_back([30, 18], 4, 8, &[8 * 7 + 8, 8 * 23]), 5);
        assert_eq!(comes_back([37, 5], 1, 4, &[4 * 36, 4 * 100]), 6);
    }

    #[test]
    fn a_part_that_ends_inside_an_element_is_refused() {
        let rows = RowsOfALevel { level: 0, layer: 0, size: [4, 4], row_byte_count: 16, row_count: 1, slice_count: 1 };
        let part = Piece {
            bytes: BytesOfTheGame { address: ADDRESS, byte_count: 8 },
            buffer: BufferHandle(5),
            offset: 0,
        };
        assert_eq!(boxes_of_a_level(&rows, 4, ADDRESS, &[part]), None);
    }
}
