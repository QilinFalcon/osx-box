//! The format of a streamed texture, from sga's number to Metal's pixel format and what the
//! tiled layout needs of it: the bytes of one element and the texels along it.
//!
//! sga's number of a format is the number the console's interface gives it
//! (`target_formats.rs` says how that was read). The game's files hold streamed textures of
//! six families of block formats, counted by record outside the game (`docs/engine/render-pipeline.md`
//! 21.1): blocks of four by four texels. In the running game seven formats of plain texels
//! came as well (seams178: the classes of the game's own table, and 26 views refused for them).
//!
//! WRITTEN DOWN, NOT DERIVED: the table below, number by number from the console's published
//! list of formats on one side and `Metal/MTLPixelFormat.h` on the other, where both say the
//! same element, components and kind of number. Listed in the README under what is written
//! down.
//!
//! The table holds every format of the console's list that Metal holds, not only those met
//! in a run. A number without a line is refused and counted with its value: the console's
//! formats without a kind of number ("typeless"), those of depth, those of video, and the
//! nine `FORMATS_METAL_HOLDS_NOT` names. The three of three components of 32 bits are in
//! Metal's header from macOS 27 on.
use crate::resources::texture::Format;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamedFormat {
    pub pixel_format_metal_number: u64,
    /// The bytes of one element: a texel, or a block of compressed texels.
    pub element_byte_count: u32,
    /// 1 for texels, 4 for blocks of four by four.
    pub texels_along_an_element: u32,
}

/// sga's number, Metal's number, the bytes of an element, the texels along it: every format
/// of the console's list that has a kind of number and that Metal holds with the same element,
/// components and order (`FORMATS_METAL_HOLDS_NOT` names the others).
const STREAMED_FORMATS: [(u8, u64, u32, u32); 63] = [
    (2, 125, 16, 1),
    (3, 123, 16, 1),
    (4, 124, 16, 1),
    (6, 122, 12, 1),
    (7, 120, 12, 1),
    (8, 121, 12, 1),
    (10, 115, 8, 1),
    (11, 110, 8, 1),
    (12, 113, 8, 1),
    (13, 112, 8, 1),
    (14, 114, 8, 1),
    (16, 105, 8, 1),
    (17, 103, 8, 1),
    (18, 104, 8, 1),
    (24, 90, 4, 1),
    (25, 91, 4, 1),
    (26, 92, 4, 1),
    (28, 70, 4, 1),
    (29, 71, 4, 1),
    (30, 73, 4, 1),
    (31, 72, 4, 1),
    (32, 74, 4, 1),
    (34, 65, 4, 1),
    (35, 60, 4, 1),
    (36, 63, 4, 1),
    (37, 62, 4, 1),
    (38, 64, 4, 1),
    (41, 55, 4, 1),
    (42, 53, 4, 1),
    (43, 54, 4, 1),
    (49, 30, 2, 1),
    (50, 33, 2, 1),
    (51, 32, 2, 1),
    (52, 34, 2, 1),
    (54, 25, 2, 1),
    (56, 20, 2, 1),
    (57, 23, 2, 1),
    (58, 22, 2, 1),
    (59, 24, 2, 1),
    (61, 10, 1, 1),
    (62, 13, 1, 1),
    (63, 12, 1, 1),
    (64, 14, 1, 1),
    (65, 1, 1, 1),
    (67, 93, 4, 1),
    (85, 40, 2, 1),
    (86, 43, 2, 1),
    (87, 80, 4, 1),
    (91, 81, 4, 1),
    (71, 130, 8, 4),
    (72, 131, 8, 4),
    (74, 132, 16, 4),
    (75, 133, 16, 4),
    (77, 134, 16, 4),
    (78, 135, 16, 4),
    (80, 140, 8, 4),
    (81, 141, 8, 4),
    (83, 142, 16, 4),
    (84, 143, 16, 4),
    (95, 151, 16, 4),
    (96, 150, 16, 4),
    (98, 152, 16, 4),
    (99, 153, 16, 4),
];

/// The console's formats with a kind of number that Metal has no pixel format for, each with
/// what is missing. A streamed texture of one is not made; it is counted with its number.
/// (The formats of depth are not here: no streamed texture is one, they are targets.)
pub const FORMATS_METAL_HOLDS_NOT: [(u8, &str); 9] = [
    (66, "one bit a texel"),
    (68, "two texels share their colour difference"),
    (69, "two texels share their colour difference"),
    (88, "a fourth byte that is no alpha: read as alpha it would not be 1"),
    (89, "ten bits a component with a bias"),
    (93, "a fourth byte that is no alpha: read as alpha it would not be 1"),
    (113, "a palette"),
    (114, "a palette with alpha"),
    (115, "four bits a component with blue lowest: Metal's has alpha lowest"),
];

fn of_the_line((_, pixel_format_metal_number, element_byte_count, texels_along_an_element): &(u8, u64, u32, u32)) -> StreamedFormat {
    StreamedFormat {
        pixel_format_metal_number: *pixel_format_metal_number,
        element_byte_count: *element_byte_count,
        texels_along_an_element: *texels_along_an_element,
    }
}

/// The format the layer makes a streamed texture of, where the table has a line for it.
pub fn format_of_a_streamed_texture(format: Format) -> Option<StreamedFormat> {
    STREAMED_FORMATS.iter().find(|line| line.0 == format.0).map(of_the_line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_format_has_a_line_or_is_refused() {
        let line = |number: u8| {
            format_of_a_streamed_texture(Format(number))
                .map(|of| (of.pixel_format_metal_number, of.element_byte_count, of.texels_along_an_element))
        };
        assert_eq!(line(98), Some((152, 16, 4)));
        assert_eq!(line(28), Some((70, 4, 1)));
        assert_eq!(line(65), Some((1, 1, 1)));
        assert_eq!(line(2), Some((125, 16, 1)));
        // Without a kind of number, and one Metal holds not.
        assert_eq!(line(97), None);
        assert_eq!(line(88), None);
    }

    #[test]
    fn a_format_is_held_or_named_as_not_held_and_never_both() {
        for (number, _) in FORMATS_METAL_HOLDS_NOT {
            assert_eq!(format_of_a_streamed_texture(Format(number)), None);
        }
    }

    #[test]
    fn no_number_stands_twice_on_either_side() {
        for (index, line) in STREAMED_FORMATS.iter().enumerate() {
            for other in &STREAMED_FORMATS[index + 1..] {
                assert_ne!(line.0, other.0);
                assert_ne!(line.1, other.1);
            }
        }
    }
}
